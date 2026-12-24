---
rfc: "2026-12-24-gate-about"
title: "What a gate run is about: a value the caller names, handed to the command and bound in the receipt"
status: draft
implementation: not-started
authors: [Fable]
created: 2026-12-24
updated: 2026-12-24
issue: "https://github.com/writfold-dev/writfold/issues/1215"
milestone: "v0.6.0-dev.92"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: What a gate run is about

A receipt says which definition ran, on which commit and which bytes in
scope. Some checks judge one more thing that is none of those: a pull
request, a brief, a claims file. Today that thing reaches the command
through the environment and the receipt does not record it, so a pass for
one reads as a pass for the next. This RFC makes it a declared, named part
of the run. It comes from field experience adopting the vocabulary on an
existing kb, where about ten gates are of this kind.

## Summary

- A mechanical or observed repository gate may declare the names of what
  one run of it is about: `about = ["pr"]` for one-line values and
  `about_files = ["brief"]` for files.
- `gate run NAME --about pr=org/repo#12 --about brief=notes/brief.md` gives
  them. A declared name that is not given, and a name given that is not
  declared, refuse the run. Nothing is guessed and nothing has a default.
- `{about.pr}` in `argv` expands to the value, as one argument or inside
  one, with no shell. `{about.brief}` expands to the path of a private copy
  of the file.
- The receipt records them: a text value as given, a file as its name, size
  and the digest of its bytes. A judgment is about one value, and only
  receipts about that value count for it. Two values never share a verdict.
- A reader that names no value judges what the run's newest receipt of the
  gate is about, and says so on the row.

Nothing changes for a gate without the keys.

## Proof obligations

**Kernel.** `writfold_core::gate::about`, small, beside `gate::bound_record`:

- `about::same(recorded, wanted) -> bool`: both are read (not empty) and
  are the same bytes. The bytes are the digest of the receipt's values in
  canonical form.
- `about::bound(same_run, same_subject, declared, recorded, wanted, intact)
  -> bool`: `gate::bound` with one more condition. A definition that
  declares `about` binds a receipt only when `same(recorded, wanted)`; a
  definition that declares none binds only a receipt that recorded none.
- `about::judged(named, newest)`: the value a judgment is about: the one
  the reader names, else the one the newest valid receipt is about.

**Theorems.**

- `about_bound_iff`: the definition of `bound`, both ways.
- `other_about_never_bound`: a receipt about another value is not bound,
  whatever its outcome, definition and content. Its corollary,
  `two_abouts_never_share`: for one judgment, two receipts about different
  values are never both bound.
- `declared_about_requires_record`: under a definition that declares
  `about`, a receipt that recorded none is not bound; and
  `undeclared_about_refuses_record`, the reverse. The requirement is the
  definition's, so a reader that leaves the value out cannot get a current
  answer from a receipt that has none (the lesson of
  [#432](https://github.com/writfold-dev/writfold/issues/432) and
  [#433](https://github.com/writfold-dev/writfold/issues/433)).
- `about_only_withholds`: `about::bound` implies `gate::bound` with the
  same facts. It never binds what was not bound and never changes an
  outcome.
- `no_about_unchanged`: with none declared and none recorded,
  `about::bound` is `gate::bound`.
- `named_wins` and `unnamed_judges_newest`: `judged` returns the reader's
  value when there is one, else the newest receipt's; so the receipt that
  decides is always about the value the row prints.
- `record_and_about`: for a record subject, bound needs the same record
  (`bound_record`) and the same value.

**Mutants.** `other-about-reads-bound` (breaks `other_about_never_bound`),
`declared-about-missing-reads-bound` (breaks
`declared_about_requires_record`), `named-about-ignored` (breaks
`named_wins`), `about-binds-unbound` (breaks `about_only_withholds`).

**Law.** The law `Calculus.recordBound` states for a KB record: a receipt
is bound only to the subject it names. `about` is expected to be a second
instance, `Calculus.aboutBound`. If it cannot be stated as one, the law is
added to `proofs/Calculus` first.

**Tested and unproved.** The flag and key readers, the form of a value, the
file read, copy and digest, the canonical form the digest is taken over,
the receipt codec, the one-pass expansion, the rows.

**Referent.** `about pr=org/repo#12` is the caller's word, recorded as
given. Writfold does not resolve it: it names a pull request, not a commit,
and says nothing about the forge's state
([#436](https://github.com/writfold-dev/writfold/issues/436) is the review
target resolved to a head). `about brief=sha256:3f2a9c41d0b2` is the digest
of the bytes the command was handed.

**Universe.** One value per judgment. The remainder is the other values the
run holds receipts about, printed under the row as `also judged`.

**Site.** The gate judgment every reader shares
(`gate::judged::judge_gate_for`). A gate that declares `about` and has no
receipt is owed.

## Motivation

About ten gates of one adopting KB judge one outside thing per run: a pull
request, a brief, a message body, a claims file. `argv` takes `{base}`,
`{gate}`, `{artifacts}`, `{candidate}` and `{source}` and nothing the
caller chooses. The workaround is the one the change-base RFC named: the
caller sets an environment variable, the command reads it and answers
unknown when it is absent. It works, and it leaves a gap in "a receipt is
about what it says":

- **The receipt does not say what was judged.** A pass for one pull request
  and a pass for the next are the same bytes apart from the time.
- **A pass carries over.** In one run, a review that passed for the first
  pull request still reads `satisfied` when the work has moved to the
  second, unless the bytes in scope happen to differ.

`gate run --record ID` solves this for a KB record: the receipt names the
record and the digest of its bytes, and is bound only for them. `units =
"each"` solves it for the members of a change. Neither covers a thing that
is not in the KB and not in the change
([#506](https://github.com/writfold-dev/writfold/issues/506), need 5).

## Behaviour

```toml
schema = "writfold-gate/1"
id = "review"
version = 1
class = "observed"
about = ["pr"]
about_files = ["brief"]
argv = ["sh", "{gate}/review.sh", "--pr={about.pr}", "{about.brief}"]
timeout_seconds = 600
scope = ["src/**"]
```

```text
$ writfold kb gate run review --about pr=org/repo#12 --about brief=notes/brief.md
gate review [satisfied] observed pass exit=0 at api@4be03f7897b6 about pr=org/repo#12 brief=sha256:3f2a9c41d0b2 scope=… paths=12 @runs/run-…/gates/review-….json:1
```

**The keys.** `about` lists names whose value is one line of text.
`about_files` lists names whose value is a file. A name is a slug
(`a-z`, then `a-z 0-9 _`, at most 32 bytes); at most four names in all,
each once across both keys. Both keys are accepted on mechanical and
observed repository gates and refused elsewhere: a candidate gate already
has its candidate, and the other classes run no command. A name the report
redactor reads as a secret's (one that ends in `token`, `password`,
`secret`, `key` and the like) is refused. The keys join the definition digest only when
written.

**The placeholder.** `{about.NAME}` expands to the value, in one pass like
the others: text a value holds is never expanded again, so `{gate}` inside
a value stays as written. It may be a whole argument or part of one.
Every declared name must appear in `argv`, and `{about.NAME}` for a name
not declared is refused: a value the command is never handed would make
receipts differ for nothing.

**Giving a value.** `--about NAME=VALUE`, once for each declared name,
split at the first `=`.

- Text: 1 to 256 bytes of UTF-8 on one line, no control character, no
  white space at either end, not starting with `-` (it could be read as an
  option). A value the report redactor reads as a secret is refused: what
  is given here is written into a tracked file and printed.
- File: a path to a regular file of at most 1 MiB, read once. Its bytes are
  copied, read-only, into the receipt's local directory (beside the output
  tails, untracked), and `{about.NAME}` is the copy's path. So the command
  reads exactly the bytes whose digest is recorded, a contained command can
  read them, and a file outside the tree works. Bytes that must not be
  written down belong here, not in a text value: a file's bytes never enter
  the receipt.

**Refusals.** Each is exit 3 with nothing run or written:

- `not run: gate review is about a pr and a brief; name them: writfold kb gate run review --about pr=VALUE --about brief=FILE`
- `gate unit declares no about named pr` (also for any `--about` on a gate
  that declares none)
- `--about pr is given twice`
- `--about pr: the value is not one line of at most 256 bytes without control characters` (and the other forms above, each named)
- `--about brief: notes/brief.md is not a regular file of at most 1 MiB (…)`

**The receipt.** One top-level key, written only for a gate that declares
the keys:

```json
"about": {
  "pr": {"text": "org/repo#12"},
  "brief": {"file": "notes/brief.md", "bytes": 5120, "digest": "sha256:3f2a…"}
}
```

`file` is the path inside the subject repository when the file is there,
else its name alone, so a receipt does not publish a home directory. What a
receipt is about, for binding, is the names with each text and each
digest; the file's name and size are for the reader.

**During the run.** The values are fixed before the command starts. After
it exits the copy is hashed again; other bytes make the outcome `unknown`
(`result.subject_moved`, note `the copy of brief changed while the command
ran`).

**Reading.** Every reader judges a gate that declares `about` for one
value:

- the value the reader names: `gate status --about pr=org/repo#12`,
  `gate lines --about …`, with every declared name given (a file is hashed
  now); or
- the value the run's newest valid receipt of that gate on that subject is
  about.

Only receipts about that value are bound. The row carries the value
(`about pr=org/repo#12 brief=sha256:3f2a9c41d0b2`). A gate with no receipt
is `open`, and its `next:` line is the `gate run` command with the names
to fill in.

**Receipts about several values in one run.**

- `gate status`: the gate's row is about the newest receipt's value. Under
  it, one line for each other value, newest first, at most five and a
  count of the rest: `also judged: pr=org/repo#11 pass @runs/…/gates/review-….json`.
  `gate status --about pr=org/repo#11` gives that value's own row. A pass
  about one value never hides in another's row, and a fail about an earlier
  value is not this value's fail.
- A plan step: `plan advance` judges the step's gates as every reader does.
  The done event names the receipt that met each gate, and so what it was
  about; `plan status --gates` prints it. When the run holds receipts about
  other values, the line says how many.
- A stop rule (`gates.met`): met or not by the same judgment; its line
  names what each such gate was about, so a session that has moved to
  another pull request without running the gate reads `review satisfied
  about pr=org/repo#12`, not `review satisfied`.

No reader can know that the work has moved to another thing unless
something says so. Here that is the next `gate run --about`, or a reader
that names the value.

**`gate verify`** re-runs the command at the recorded commit with the
recorded values: a text value as recorded; a file from the local copy when
its digest is still the recorded one, else from `--about NAME=FILE` when
that file has the recorded digest. Otherwise the answer is `inconclusive`
(`the bytes this receipt was about are not here`), never `agree`.

**Statements.** `gate attest` and `gate waive` on a gate that declares
`about` are refused in the first slice: a statement that names no value
would stand for all of them. The second slice gives them `--about`.

**The receiver.** `handoff check` judges the origin's receipts as every
reader does and prints what each was about. `handoff receive`, which runs
the command again, hands over the recorded text values and needs
`--about NAME=FILE` with the recorded digest for a file; without it that
gate is not accepted (`about-not-here`). Second slice.

**What an existing setup can notice.** Nothing, until a definition uses the
keys.

## Design

- The definition reader gains the two keys beside `base`; `places` gains
  `{about.NAME}` (the scanner accepts one `.` in a name; an older binary
  refuses the key before it reads `argv`).
- `gate run` reads and checks the values after the definition and before
  the premises and the base, copies the files into the receipt's local
  directory (`<KB git dir>/writfold/gates/<run>/<receipt>/about/<name>`),
  and passes the values to `places::expand`.
- The receipt codec writes and reads `about`. A receipt of a gate without
  the keys is byte for byte what it is today.
- `judged::judge_gate_for` computes the value judged (`about::judged`) and
  each receipt's `bound` through `about::bound`. There is one call site.
  `seq` keeps counting over all of a gate's receipts on a subject, so
  "newest" is defined across values.
- No run-level state, no index table and no new schema name:
  `writfold-gate/1` and `writfold-gate-receipt/1` each gain optional keys,
  as for premises and the base.

## Compatibility and reversibility

No compatibility is owed (#486). An older binary refuses a definition with
the keys (unknown keys are refused), so the gate reads `[invalid]` and owed
there: it fails closed. An older binary that reads a newer receipt checks
its digest over the whole object and ignores `about`, but it has no valid
definition to judge it under. A receipt written before a definition gained
the keys is stale by the definition digest, and not bound by
`declared_about_requires_record`. Removing the keys changes the digest, so
receipts read `stale`; none is relabelled.

## Alternatives

- **The environment, as today.** Nothing is recorded, so nothing is bound.
  This is the gap.
- **The name `input`** (`--input pr=…`, `{input.pr}`), as the report
  suggested. `inputs` is already a key with another meaning: the files
  beside the definition that join its digest. `input` and `inputs` would
  both be valid keys one letter apart, which undoes "a misspelt key is
  refused". `about` is also the word the code already uses for the record a
  receipt is about.
- **One key, the kind given at the call** (`--about brief=@notes/brief.md`).
  The caller could then leave the `@` out and get a pass about a file's
  name. The definition says which names are files.
- **The file's path handed over, not a copy.** The file could change
  between the digest and the command's read, a contained command may not
  see it, and a verify would need the original place.
- **Every value judged in the run must pass.** A brief that failed and was
  rewritten is another value; its old failure would hold the gate until
  each attempt was set aside by hand.
- **The run is about one value, fixed by its first receipt.** One more
  place for the same fact and a second writer, as the change-base RFC found
  for a base on the run; and a run may rightly judge several messages.
- **`--record` for everything.** A pull request is not a KB record, and
  writing one for each would put forge state in the KB.
- **A message that leaves through a delivery mode** is a candidate already:
  `deliver check` judges the payload that is posted, and `posted:<mode>`
  holds the step. `about_files` is for what is judged and not delivered.

## Evidence and tests

Kernel property tests beside `bound_record`'s. Integration tests:

- two runs of one gate about two values: each value's status is its own; a
  fail about the first is not the second's; a pass about the first does not
  satisfy a reader that names the second;
- a reader that names none prints the newest value and lists the other;
- every refusal above, each leaving no receipt and no local directory;
- a value holding `{gate}`, spaces, `#`, `;` and `$(…)` reaches the command
  as one unchanged argument (the command prints its `argv`);
- a file changed after the run leaves the receipt about the recorded
  digest; a reader that names the file now finds no bound receipt;
- the copy changed by the command gives `unknown`;
- a secret-shaped text value and a secret's name are refused;
- `gate verify` with the copy present, with it gone and the file given, and
  with neither;
- a gate without the keys writes the same receipt bytes as before;
- removing `about::bound` from the shared judgment fails a test;
- `plan advance` and a `gates.met` rule print what the gate was about.

Proofs, unit and quality gates.

## Rollout

1. The kernel, its theorems, mutants and links, in the claims run of
   v0.6.0-dev.92
   ([#1214](https://github.com/writfold-dev/writfold/issues/1214)).
2. The keys, the placeholder, `--about` on `gate run`, `gate status`,
   `gate lines` and `gate verify`, the receipt, the shared judgment, the
   rows of `plan status` and stop rules, the guide
   ([#1215](https://github.com/writfold-dev/writfold/issues/1215)). Same
   release, after 1.
3. `--about` on `gate attest`, `gate waive` and `handoff receive`. Not
   scheduled.

## Unresolved questions

- Owner: the word. `about` is proposed for the reasons under Alternatives;
  `given` and `input` were weighed.

## Decision log

- 2026-12-24: drafted from field experience adopting the vocabulary on an
  existing kb.
