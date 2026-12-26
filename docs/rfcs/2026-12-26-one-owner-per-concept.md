---
rfc: "2026-12-26-one-owner-per-concept"
title: "One owner per concept: a table of owners that the quality gate holds, and what a second implementation must show"
status: accepted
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

It adds one more check, found necessary while this was written: a function
that `laws/laws.toml` links to a theorem and that no program calls is
refused. On `main` there are 29 of them
([#1692](https://github.com/writfold-dev/writfold/issues/1692)); the
compiler finds them in about 40 seconds.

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
| A session's requests and tokens | 3 sums | yes, run: 6, 5 and 4 requests for one session ([#1693](https://github.com/writfold-dev/writfold/issues/1693)) |
| A law's kernel and the code that runs | 29 kernels of 422 | the proved function is called by no program ([#1692](https://github.com/writfold-dev/writfold/issues/1692)) |

In every row the first implementation was in the tree when the second was
written. The existing checks could not see it. `boundaries.toml` orders
modules and says nothing of what a module is for. The laws register ties a
kernel to its theorem and is silent about a second function that decides
the same thing outside the kernel, and about whether the kernel is called
at all. Review did not catch it either: a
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

A third pair is tolerated for another reason: the two are not meant to be
equal, and only one of them is read by a decision. `scripts/gate` writes a
receipt of its own (`scripts/writfold_evidence.py`,
`qualification/gate-receipt.schema.json`) beside the KB's receipt of the
same run. The first is the runner's record of one run and binds the whole
checkout while it runs; the second binds the gate's declared scope
afterwards, and it alone is asked whether a gate is met (`gate status`,
`gate lines`, which the release script reads). Such an entry says `apart`
in place of `held_by`, and what holds it is a mark: no file but the runner
names a field of the runner's receipt.

```toml
[[concept]]
name = "gate-receipt"
what = "the record that a gate ran on these bytes, which a decision reads"
owner = "crates/writfold-kb/src/gate/receipt.rs"
marks = [{ literal = "gate_definition_digest" }]   # a field only the runner's receipt has
second = [
  { module = "scripts/writfold_gate.py", apart = "the runner's own record of one run; nothing reads it to decide" },
]
```

### Callers that do part of the job themselves

A mark finds a second implementation that touches the same primitive, names
the same file or has the same shape. Some concepts have none of these: they
are a job made of parts. For those a row lists its callers, and each caller
says which parts of the job it does itself:

```toml
[[concept]]
name = "words-that-act"
what = "a word of the prompt that begins with a trigger: where it may begin and end, whether it acts when sent, which rows match its letters, their order and bound, which letters are shown as matched, what a pick replaces, which row Enter takes and when it sends"
owner = "crates/writfold-harness-view/src/words"   # crates/writfold-words after #1689
parts = ["where it may begin and end", "whether it acts when sent", "which rows match", "their order", "which letters are shown as matched", "what a pick replaces", "which row Enter takes"]
marks = [
  { item = "enum with variants NameRun and PathRun" },   # a copy of the classes
  { path = "select_nth_unstable" },                      # a second list cut to a bound after an order
]
evidence = "Words.lean of the RFC, with its planted mistakes; words/rank/tests.rs; proofs/words from #1689"
callers = [
  { module = "paths",    own = ["where it may begin and end", "what a pick replaces", "which row Enter takes"] },  # until #1686, #1687
  { module = "slash",    own = ["which rows match", "their order"] },   # until #1685
  { module = "models",   own = ["which rows match"] },                  # until #1685
  { module = "sessions", own = ["which rows match"] },                  # until #1685
  { module = "drafts",   own = ["which rows match"] },                  # until #1685
  { module = "declared", own = ["which rows match"] },                  # until #1685
  { module = "effort",   own = [], why = "a slider: what is typed moves the handle to a stop and removes no row" },
]
```

This is the row of the trigger machinery
([#1684](https://github.com/writfold-dev/writfold/issues/1684), RFC in pull
request #1691), in the words its author and this RFC settled together. The
focus and the keys stay with `keys-that-move` (`list.rs`), the drawing with
the layout kernel's row. The rule for a held focus is proved in that RFC's
`Words.lean` as the rule `List::at` follows; that is evidence for
`keys-that-move`, not a second owner. The row is added to `owners.toml`
with [#1685](https://github.com/writfold-dev/writfold/issues/1685), whose
text holds the wording in force; the counts of its laws are kept there and
in its RFC, not here.

The step takes the references between modules from the graph that
`xtask boundaries` already builds, and holds four things:

- a module that names the owner and is not in `callers` fails;
- a part in `own` must be one of the row's `parts`, word for word; `what`
  is prose for a reader and `parts` are the names the step compares;
- `own` is recorded when the row is added and only shrinks, as `against`
  does: a caller may not gain a part, and a new caller may not own a part
  that another caller owns;
- a caller with nothing in `own` that still needs a word says `why`.

The parts that two callers own when the row is added are its present
breaches. Above, five modules each decide "which rows match" themselves;
the comments name the issue that takes each away.

The row's meaning, in its author's sentence: nothing but `words` decides
whether a candidate matches what is typed, or in which order rows stand. A
list that selects rows by what is typed takes them from `words::rank`; a
module that does it itself is a breach, also when it only calls `contains`
or `starts_with`.

### Would it have caught `/` and `@`

No mark would have: the two lists share the focus and the keys
(`slash::Key` wraps `list::Key`, and both hold a `list::List`), and differ
in parts that have no primitive. `/` opens when the whole prompt begins
with it (`slash.rs:341`, `shows`); `@` opens for a word at the cursor,
anywhere (`paths.rs:35`, `word`). Each matches and ranks by itself, and
`@` draws its own rows (`paths/files.rs:131`).

The `callers` part would have asked the question on the day. `list.rs` was
cut out of `/` on 22 December; `@` became a caller on 23 December. Had the
list had a row that day, with `slash` as its caller owning "where the word
may begin", "which rows match" and "their order", the change of 23 December
fails until `paths` is listed, and its entry has to say that it does the
same three parts itself. A new caller that owns a part another caller owns
is the refusal, and its fix is the trigger machinery one day after the list
existed and not after a release.

It asks; it does not detect. A caller that lists its parts untruthfully
passes. For `words-that-act` the two marks catch a copy of the classes and
a second bounded cut; they do not catch a filter by `contains`. That is
what `callers` is for, and the step of the machinery that removes the last
of them ([#1686](https://github.com/writfold-dev/writfold/issues/1686))
adds a test of its own that no second tokenizer, matcher or list state is
left. What makes the answer cheap to give truthfully is that the parts are
named in the row, in words, and that the entry is in the diff a reviewer
reads.

For the concepts that no row names yet the table helps as a list of laws
does: `docs/writfold/owners.md`, generated from it as `laws.md` is from the
register, is one page to read before writing a module.

### A proved kernel is called

The owner of a decision is its kernel in `writfold-core`, and
`laws/laws.toml` is already the table: a `[[link]]` names the function and
its theorem. Nothing there, and nothing in `proofs/claims.toml`, names a
caller. So a kernel can be proved, be listed on `docs/writfold/laws.md` as
what the law holds of, and be called by no program, while other code
decides in its place. That is the most serious kind of second
implementation, and 29 of the 422 linked kernels are in it today
([#1692](https://github.com/writfold-dev/writfold/issues/1692)).

The check:

```text
$ cargo run -q -p writfold-xtask -- kernels
laws/laws.toml: `native.run.credits` is linked to Writfold.Core.Conform.credits_implements and nothing outside test code reaches it
  call it where the decision is taken, move its laws to the kernel that runs, or say `runs = false` with an issue in its row
KERNELS failed: 1 linked kernel does not run (28 listed with `runs = false`, 393 run)
```

- A `[[link]]` whose function nothing outside test code reaches, directly
  or through another function of the kernel crate, is refused, unless its
  row says `runs = false` and `issue = <number>`.
- A row that says `runs = false` and is reached is refused too, so the
  list does not outlive its reason.
- The count of `runs = false` rows is printed and may only fall
  (`xtask kernels --lower`, as `against`).
- The generated laws page prints such a row as "proved, not yet run", apart
  from the laws that hold of what runs.

It asks the compiler, not a text search. A text search for the names gave
8 uncalled kernels, then 50, then 25, depending on how imports, re-exports
and equal names in other modules were guessed; the compiler gave 29 and
said where each of the other 393 is used. The step copies the tracked
source into its own folder under `target/`, puts
`#[deprecated(note = "probe:<path>")]` before each linked function there,
runs `cargo check --workspace --message-format=json` with
`RUSTFLAGS="--cap-lints warn"` and collects the `deprecated` messages by
their note. The lint is silent inside a marked function, so a second run
marks only the functions the first run saw no use of: one that then has a
use is reached through another kernel. `cargo check` without `--tests`
builds no test code, and the workspace has no feature that turns code on
in a release build. The checkout itself is not touched, which
`scripts/gate` requires.

Cost in the gate: two checks of the workspace, 20 s and 12 s on four cores
with nothing built before, so about 40 s with the copy. It needs no proof
run and no Lean.

The same run gives each kernel's callers, which answers "through which
function does a caller reach this law": of the 393 kernels that run, 332
are called from outside the kernel crate, 252 of them by exactly one
function and 80 by more; 327 from one crate and 5 from two; 61 only by
another function of the kernel crate. These are not written by hand into
`owners.toml`: 422 rows that the compiler can derive would be a second
copy of what the source says. The step writes them into the generated page
(`docs/writfold/owners.md`, "Kernels and their callers"), and the quality
gate refuses a stale page, so a new caller of a proved kernel is a line in
a diff. The inventory of
[#1396](https://github.com/writfold-dev/writfold/issues/1396)
(`laws/wiring.toml`: for each call site the test that fails when it is
miswired) takes its call sites from this run and need not find them again.

### How the most serious kind was looked for

"A law proved for one implementation while a second runs unproved" was
looked for in three ways on `main`. Each can be repeated; each has a limit.

1. **Is the proved function called?** The compiler run above. Result: 29
   linked kernels that no program calls, carrying 60 citations of laws; for
   13 the same law is also cited for a kernel that runs, 47 are cited only
   for functions that do not run. Eight module comments of running code
   name one of the 29 as their authority. Limit: it says that the proved
   function does not decide, not what decides in its place; for each of
   the 47 laws that is
   [#1692](https://github.com/writfold-dev/writfold/issues/1692).
2. **Is the kernel's answer built anywhere else?** For each of the 84 enum
   types that a linked kernel returns, every place outside the kernel
   crate and outside tests where a value of that type is constructed and
   not matched. The eleven types that are answers only and never inputs
   (`Decided`, `Far`, `Admit`, `Admission`, `Effect`, `Route`, `Cover`,
   `Heard`, `Decision`, `Owed`, `Kept`) were read site by site. Result:
   every site passes on a kernel's answer or builds an input, with two
   kinds of exception that are known and commented: the engine sets
   `Effect::Network` for a web call and `Effect::Read` for a report before
   the kernel is asked (`crates/writfold-harness/src/engine/effect.rs`,
   #677, #889), and it builds a `Decision::Deny` for a call whose
   arguments could not be read. Limit: a second implementation with a
   result type of its own is not found; the other 73 types are also
   inputs, and their sites were counted and not all read.
3. **Does a function of the same name decide the same thing?** The 347
   distinct names of linked kernels against every function of the same
   name outside the kernel crate: 1,314 definitions, 135 of them with a
   name used at most three times and a body of six lines or more that does
   not name the kernel. Their heads were read. Result: none computes its
   kernel's answer again. One near case: `writfold-kb`'s
   `plan::recheck::Decided` has six cases where the kernel's has three;
   two of the others are rechecked through another kernel and through a
   second call of `still_stands` in `plan/adopt.rs`. Limit: a second
   implementation under another name is not found. That is how the two
   URL normalisers, neither of them proved, went unseen.

What none of the three sees: a decision restated in a script, in a prompt
or in a guide. The first check is the only one of the three that is cheap
and exact enough for a gate, and it is the one that found something.

## Proof obligations

None: no decision logic changes. The steps are tooling and are tested, not
proved: for each kind of mark and for `callers` a test with a planted
breach that must fail and a listed second that must pass, a test that
`--lower` never raises a count (the tests of `boundaries` are the
pattern), and for the kernels a planted link to an uncalled function that
must fail, the same link with `runs = false` that must pass, and a
`runs = false` on a called function that must fail.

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
- `tools/writfold-xtask/src/kernels.rs`: the copy, the marks, the two
  compiler runs and the judge, as above. `xtask kernels` runs alone;
  `xtask quality` calls it. `laws/law_coverage.py` accepts `runs` and
  `issue` in a `[[link]]` and refuses `runs = false` without an issue;
  `laws/laws_page.py` prints such rows apart.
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
| `words-that-act` | `words` of the view, then `crates/writfold-words` ([#1684](https://github.com/writfold-dev/writfold/issues/1684)) | the classes' enum, `select_nth_unstable`; `callers` with their parts | 5 modules match by themselves, `paths` owns 3 parts |
| `gate-receipt` | `crates/writfold-kb/src/gate/receipt.rs` | the literal `"gate_definition_digest"` | 0, one `second` that is `apart` |
| `a-sessions-use` | one fold beside `event::Used` ([#1693](https://github.com/writfold-dev/writfold/issues/1693)) | `callers` with their parts: what a request is, which counts are added | 3 modules add up by themselves |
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
closes with its row's `against` empty. The kernels check passes on the
commit that adds it with the rows of
[#1692](https://github.com/writfold-dev/writfold/issues/1692) that are
still open marked `runs = false`.

## Rollout

0. The kernels check, in v0.6.0-dev.91.8 with the outcome of
   [#1692](https://github.com/writfold-dev/writfold/issues/1692): what is
   wired, restated or deleted there passes, and what is undecided carries
   `runs = false`.
1. The step, the page, the `plain-read` row and the three `second` pairs
   that exist, in v0.6.0-dev.91.9. Moves no product code.
2. A row with its `against` list for each concept of the table, in the
   change that settles its owner
   ([#1673](https://github.com/writfold-dev/writfold/issues/1673),
   [#1674](https://github.com/writfold-dev/writfold/issues/1674),
   [#1676](https://github.com/writfold-dev/writfold/issues/1676) to
   [#1681](https://github.com/writfold-dev/writfold/issues/1681),
   [#1693](https://github.com/writfold-dev/writfold/issues/1693), and
   `words-that-act` with
   [#1685](https://github.com/writfold-dev/writfold/issues/1685)).
3. After that a new concept adds its row when its second user appears, not
   before: one caller needs no owner.

## Unresolved questions

None. Decided on 26 December 2026:

- Step 1 goes before v0.6.0-dev.92, so that the cut of `writfold-kb` into
  crates lands under it: it is a day of tooling and the cut moves exactly
  the modules the first rows name.
- A `second` entry does not need the owner's word: the entry is visible in
  the diff, and the gate checks that what holds the pair exists.
- The decisions the first rows wait for are taken and written into their
  issues: a network URL's path is compared without case, a local path as
  written, a port is kept
  ([#1673](https://github.com/writfold-dev/writfold/issues/1673)); the KB
  is found in the order `--kb`, `$WRITFOLD_KB`, `.writfold/kb.toml`, the
  nearest KB above, `~/kb`
  ([#1676](https://github.com/writfold-dev/writfold/issues/1676)); the
  operator's folder is under `XDG_CONFIG_HOME` when that is absolute, for
  every file ([#1677](https://github.com/writfold-dev/writfold/issues/1677));
  a session's command gets TERM before KILL
  ([#1678](https://github.com/writfold-dev/writfold/issues/1678)).

## Decision log

- 2026-12-26: drafted from the read for divergent implementations
  ([#1672](https://github.com/writfold-dev/writfold/issues/1672)).
- 2026-12-26: the two open questions and the four decisions of the first
  rows settled as their defaults. How the most serious kind was looked for
  written down; doing so with the compiler found 29 linked kernels that no
  program calls
  ([#1692](https://github.com/writfold-dev/writfold/issues/1692)), and
  the check for it added, for v0.6.0-dev.91.8. The example row of
  `callers` replaced by `words-that-act`, worded with the trigger
  machinery's RFC. The Python gate receipt listed as a tolerated second
  that is `apart`. Accepted under the owner's standing approval.
- 2026-12-26: the row `words-that-act` follows the accepted RFC of the
  trigger machinery (pull request #1691): its last part reads "which row
  Enter takes and when it sends", and the counts of its laws are no longer
  repeated here, where they went stale within the day. A row with
  `callers` names its `parts` in a field of their own, so that `own` is
  compared with exact names and `what` stays prose.
