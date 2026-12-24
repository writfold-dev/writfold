---
rfc: "2026-12-24-gate-about"
title: "What a gate run is about: a value the caller names, handed to the command and bound in the receipt"
status: accepted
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
  and the digest of its bytes.
- **The text values are the receipt's subject. The files are the state in
  which that subject was judged**, as the bytes in scope are. A receipt
  counts only for its own subject, and within one subject the newest valid
  receipt decides.
- **A reader that names no subject needs every subject the run holds
  receipts about to be met**, and says which one is not. A reader that
  names one is about that one, and what it writes records the name and the
  subjects that were not met.
- A subject can be waived (`gate waive --about`, where the gate accepts a
  waiver) and, when the run should not answer for it at all, withdrawn
  (`gate withdraw --about`), each a recorded statement with a reason.

Nothing changes for a gate without the keys.

## Proof obligations

**Kernel.** `writfold_core::gate::about`, beside `gate::bound_record`:

- `about::same(recorded, wanted) -> bool`: both are read (not empty) and
  are the same bytes. The bytes are the digest of the names and their text
  values in canonical form. File digests are not in them.
- `about::bound(same_run, same_subject, declared, recorded, wanted, intact)
  -> bool`: `gate::bound` with one more condition. A definition that
  declares `about` binds a receipt or a waiver only when
  `same(recorded, wanted)`; one that declares none binds only what
  recorded none.
- `about::fresh(recorded, given) -> bool`: every file a reader gave has
  the digest the receipt recorded for that name.
- `about::withdrawn(same_run, same_subject, recorded, wanted, intact,
  seen, receipts) -> bool`: the withdrawal is bound to the subject as a
  waiver is, and `seen`, the digests of the receipts it names, holds the
  digest of every valid receipt about the subject now. Numbers play no
  part: a receipt it did not name spends it.
- `about::answer(named, subjects) -> Met | Unmet(i) | NoneYet |
  AllWithdrawn`: over the
  subjects' standings (each met or not under the gate's `accept`, by the
  proved `policy::met`, and withdrawn or not). With a name: that subject's
  own standing. With none: `Met` when at least one subject is not
  withdrawn and every subject that is not withdrawn is met; else the
  newest one that is not; else `NoneYet` when there is no subject and
  `AllWithdrawn` when every one is withdrawn. A named subject that is not
  there is `NoneYet`. All but `Met` are owed.

**Theorems.**

- `about_bound_iff`: the definition of `bound`, both ways.
- `other_subject_never_bound`: a receipt about another subject is not
  bound, whatever its outcome, definition and content. Its corollary,
  `two_subjects_never_share`: for one wanted subject, two receipts about
  different subjects are never both bound.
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
  `about::bound` is `gate::bound`, and `answer` over the one subject is its
  standing.
- `file_is_state`: `bound` takes no file digest, so two receipts whose
  text values agree are about the same subject whatever files they
  recorded. The theorem states the other half: a reader that gives no file
  takes any recorded state (`fresh(recorded, []) = true`).
- `other_file_never_fresh`: a reader that gives a file with another digest
  never reads that receipt as current.
- `unnamed_met_needs_every_subject`: `answer(none, s) = Met` implies that
  every subject of `s` that is not withdrawn is met, and that one exists.
  With no withdrawal: every subject is met.
- `unmet_is_named`: `answer(none, s) = Unmet(i)` implies that subject `i`
  is not withdrawn and not met, and no newer one is so. It is about a
  reader that names none: a named subject that is withdrawn and not met is
  `Unmet(i)` too.
- `named_judges_one`: `answer(i, s) = Met` exactly when subject `i` is met,
  whatever the others are.
- `withdrawal_never_meets`: when every subject is withdrawn the answer is
  not `Met`. A withdrawal takes a subject out of the question and adds no
  met one.
- `withdrawal_needs_another_met`: if the answer is `Met` after subject `i`
  is withdrawn, some other subject is not withdrawn and is met on its own
  (under an `accept` with `waived`, a waiver counts).
- `nothing_asked_says_why`: with every subject withdrawn the answer is
  `NoneYet` when there is none and `AllWithdrawn` when there are some.
- `unseen_receipt_spends_withdrawal`: a valid receipt whose digest the
  withdrawal does not name makes `withdrawn` false, whatever its number and
  however many it names.
- `unbound_withdrawal_covers_nothing`: a statement that is not intact, or
  of another run or subject, makes `withdrawn` false.
- `record_and_about`: for a record subject, bound needs the same record
  (`bound_record`) and the same subject.

**Mutants.** Each with the theorem it must break:

| Mutant | Breaks |
|---|---|
| `other-about-reads-bound` | `other_subject_never_bound` |
| `declared-about-missing-reads-bound` | `declared_about_requires_record` |
| `about-binds-unbound` | `about_only_withholds` |
| `file-makes-a-subject` | `file_is_state` |
| `given-file-ignored` | `other_file_never_fresh` |
| `newest-stands-for-all` | `unnamed_met_needs_every_subject` |
| `named-about-ignored` | `named_judges_one` |
| `withdrawal-meets` | `withdrawal_never_meets` |
| `withdrawal-by-number` | `unseen_receipt_spends_withdrawal` |
| `withdrawal-unchecked` | `unbound_withdrawal_covers_nothing` |
| `all-withdrawn-reads-none` | `nothing_asked_says_why` |

**Law.** The law `Calculus.recordBound` states for a KB record: a receipt
is bound only to the subject it names. `about` is expected to be a second
instance, `Calculus.aboutBound`. The answer over subjects is a new law,
`Calculus.everySubject`: a question that names no subject is answered yes
only when it holds of each. If either cannot be stated as written, the law
is added to `proofs/Calculus` first.

Law U (`account::member`: a filing that reads is judged whatever anyone
stated) is unchanged. A withdrawn subject's receipts stay in the account
and keep their standing on their row; the withdrawal is counted in
`about::answer`, not in the account.

**Tested and unproved.** The flag and key readers, the form of a value, the
file read, copy and digest, the canonical form the digest is taken over,
the receipt and statement codecs, the one-pass expansion, the rows.

**Referent.** `about pr=org/repo#12` is the caller's word, recorded as
given. Writfold does not resolve it: it names a pull request, not a commit,
and says nothing about the forge's state
([#436](https://github.com/writfold-dev/writfold/issues/436) is the review
target resolved to a head). `brief=sha256:3f2a9c41d0b2` is the digest of
the bytes the command was handed.

**Universe.** Every subject the run holds a receipt or a waiver about, for
that gate on that repository. Each has its row. The remainder is the
withdrawn ones, printed with who withdrew them and why.

**Site.** The gate judgment every reader shares
(`gate::judged::judge_gate_for`). A gate that declares `about` and has no
subject is owed.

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

### Declaring and giving

**The keys.** `about` lists names whose value is one line of text.
`about_files` lists names whose value is a file. A name is a slug
(`a-z`, then `a-z 0-9 _`, at most 32 bytes); at most four names in all,
each once across both keys. Both keys are accepted on mechanical and
observed repository gates and refused elsewhere: a candidate gate already
has its candidate, and the other classes run no command. A name the report
redactor reads as a secret's (one that ends in `token`, `password`,
`secret`, `key` and the like) is refused. The keys join the definition
digest only when written.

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
else its name alone, so a receipt does not publish a home directory.

**During the run.** The values are fixed before the command starts. After
it exits the copy is hashed again; other bytes make the outcome `unknown`
(`result.subject_moved`, note `the copy of brief changed while the command
ran`).

### Subject and state

The text values of a receipt are its **subject**: the thing that was
judged. `pr=org/repo#12` and `pr=org/repo#13` are two subjects, and a
receipt about one is never bound for the other.

The files are the **state** in which that subject was judged, as the bytes
in scope are. A brief that failed, was rewritten and passed is one subject
judged twice, and the newer receipt decides as for any gate. Because a
file given from outside the tree has no history but the receipts, a rerun
with other bytes says so:

```text
# note: brief is not the file last judged about pr=org/repo#12 (was sha256:77aa01c2e9d4, fail @runs/run-…/gates/review-….json)
```

and that subject's row in `gate status` carries one line, `earlier:
brief=sha256:77aa01c2e9d4 fail @…`, while the receipt before the deciding
one recorded another digest.

A gate that declares only files has one subject. It is judged as any gate
is: the newest valid receipt decides, and its row says which bytes
(`about brief=sha256:3f2a9c41d0b2`).

### Reading

A reader names a subject with every declared text name: `--about
pr=org/repo#12`. It may also give a file, `--about brief=FILE`, hashed
now; a receipt that recorded other bytes for that name then reads `stale`
(`why: the brief given is not the one judged`). A reader that gives no
file takes the recorded state as it is. `--about` is taken by `gate
status`, `gate lines`, `plan advance` and `handoff check`.

**A reader that names no subject is about all of them.** The gate is met
only when every subject the run holds a receipt or a waiver about is met,
and at least one is. This holds for every reader, so that met keeps one
meaning: `gate status`, `gate lines`, `plan advance`, `plan status`,
`resume`, `kb check`, `handoff check`, and the `gates.met`, `gate:<id>` and
`step.met` requirements, which have no way to name one.

```text
$ writfold kb gate status
gate review [satisfied] observed pass exit=0 at api@4be03f7897b6 about pr=org/repo#13 brief=sha256:3f2a9c41d0b2 scope=… paths=12 @runs/run-…/gates/review-….json:1
gate review [failed] observed fail exit=1 at api@4be03f7897b6 about pr=org/repo#12 brief=sha256:77aa01c2e9d4 scope=… paths=12 @runs/run-…/gates/review-….json:1
  next: writfold kb gate run review --about pr=org/repo#12 --about brief=FILE
  or, when this run does not answer for it: writfold kb gate withdraw review --about pr=org/repo#12 --reason TEXT --by WHO
```

- `gate status` and `gate lines` print a row for each subject, newest
  first. A subject that is not met is always printed; met ones past five
  are counted (`and 7 more subjects met`). A gate with no subject is
  `open`, and its `next:` line is the `gate run` command with the names to
  fill in.
- `plan advance` refuses, exit 3, with `owes: review about pr=org/repo#12
  [failed]` and the same two `next:` lines.
- A stop rule's line names it too: `gate review about pr=org/repo#12
  [failed]`.

**A reader that names one is about that one.** `plan advance --about
pr=org/repo#13` judges, for each gate of the current step that declares
`pr`, that subject alone; a gate of the step that declares other names is
judged as with no name, and a name no gate of the step declares is
refused. The done event records the subject it was about and each other
subject that was not met then, with its standing:

```json
"gates": [{"gate": "review", "about": {"pr": "org/repo#13"}, "met_by": "runs/…/gates/review-….json",
           "not_met": [{"about": {"pr": "org/repo#12"}, "standing": "failed"}]}]
```

`plan status --gates` prints both. So a failure that was left behind is
left by a named, recorded choice, and never by a later pass about
something else.

### Statements about a subject

**A waiver.** `gate waive review --about pr=org/repo#12 --reason TEXT --by
WHO` waives that subject, with its reason as today: the statement records
the text values, is bound to that subject, the definition and the bytes as
a receipt is, and goes stale the same way. `gate waive` with no `--about`
on a gate that declares a text name is refused (`a waiver of review names
what it is about: --about pr=VALUE`): no waiver stands for every subject.
On a gate that declares only files there is one subject and `gate waive`
is as today. `accept` holds as today: on a gate whose `accept` leaves out
`waived`, the waiver is refused.

**A withdrawal.** A subject can be one the run should never answer for: a
mistyped number, or a pull request that was merged while the run went on
to the next. Its command may never pass. A waiver does not fit: it is
refused where `accept` leaves it out, and it goes stale with every edit.
So:

```text
$ writfold kb gate withdraw review --about pr=org/repo#21 --reason "mistyped; meant #12" --by owner
gate review [failed] observed fail exit=1 at api@… about pr=org/repo#21 … @runs/run-…/gates/review-….json:1 !withdrawn
  withdrawn: mistyped; meant #12 (by owner, 2026-12-24T10:02:11Z) @runs/run-…/statements/withdrawn-….json:1
```

- It is a statement, `runs/<run>/statements/withdrawn-<time>-<hex>.json`
  (`kind: "withdrawn"`: the gate, the text values, the digests of the
  subject's valid receipts then, the reason, who, when). A subject that has
  only a waiver is withdrawn with an empty list.
- A withdrawn subject is not asked about by a reader that names none. Its
  receipts are still read and judged: the row keeps its standing, flagged
  `!withdrawn` with who and why. A reader that names it gets its standing.
- It meets nothing. A gate whose subjects are all withdrawn is owed, under
  every `accept`.
- It is about the subject, not the bytes in scope, so it does not go stale
  when the tree moves. A receipt about the subject that it does not name,
  as a later `gate run` writes, spends it (`[spent]`), and the subject is
  asked about again. `seq` is not used: two runs at once can give two
  receipts one `seq`, and the second would then stay hidden.
- Refused, exit 3, nothing written: a subject the run holds no receipt or
  waiver about; a gate that declares no text name; no `--about`.
  `gate waive --about` for a subject that is withdrawn is refused too: run
  it again, or leave it withdrawn.

It gives no more than naming does: `plan advance --about` already lets the
caller say which subject a step is about. The withdrawal is the same
choice, on the record, for the readers that cannot be given a name.

### Elsewhere

**`gate verify`** re-runs the command at the recorded commit with the
recorded values: a text value as recorded; a file from the local copy when
its digest is still the recorded one, else from `--about NAME=FILE` when
that file has the recorded digest. Otherwise the answer is `inconclusive`
(`the bytes this receipt was about are not here`), never `agree`.

**The receiver.** `handoff check` judges the origin's receipts as every
reader does: with no name, every subject; with `--about`, that one. A
statement is never a pass there, as today. `handoff receive`, which runs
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
- The receipt codec writes and reads `about`. A waiver of such a gate
  gains `about` with the text values. A receipt or statement of a gate
  without the keys is byte for byte what it is today.
- `judged::judge_gate_for` groups the gate's receipts and waivers by
  subject, judges each group as a gate is judged today (`about::bound`,
  then `gate::state` and `policy::met`), reads the withdrawals
  (`about::withdrawn`, over the digests of every valid receipt of the
  subject) and asks `about::answer`. There is one call site. A gate with
  only files still needs a subject digest that is not empty (the digest of
  no text values), or `bound` binds none of its receipts.
  `seq` keeps counting over all of a gate's receipts on a repository, so
  "newest" is defined across subjects.
- No run-level state, no index table and no new schema name:
  `writfold-gate/1`, `writfold-gate-receipt/1` and `writfold-statement/1`
  each gain optional keys or a kind, as for premises, the base and
  set-aside.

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
- **The name `input`** (`--input pr=…`, `{input.pr}`). `inputs` is already
  a key with another meaning: the files beside the definition that join
  its digest. `input` and `inputs` would both be valid keys one letter
  apart, which undoes "a misspelt key is refused". `about` is also the
  word the code already uses for the record a receipt is about.
- **A reader that names nothing judges the newest receipt's subject.** The
  first draft. The review of #12 fails, the same gate passes for #13, and
  the step is met with #12's failure in a line below it: close to the
  mix-up this RFC exists to end. It would be fine for a row and is wrong
  for an answer, and `gate status` gives both.
- **The files in the subject too.** Then a rewritten brief is another
  subject and its old failure holds the gate until it is set aside by
  hand. Text values name different things; a file is the same thing in
  another state.
- **Only a waiver for a subject that was a mistake.** Under `accept =
  ["satisfied"]` it is refused, the mistyped subject's command can never
  pass, and a stop rule has no way to name another: the session is held
  with no recorded way out. Where a waiver is accepted it goes stale with
  every edit and has to be made again. Hence the withdrawal.
- **A waiver taken under every `accept` when it names a subject.** One
  word with two meanings, and it would make `accept` say less than it
  reads.
- **One key, the kind given at the call** (`--about brief=@notes/brief.md`).
  The caller could then leave the `@` out and get a pass about a file's
  name. The definition says which names are files.
- **The file's path handed over, not a copy.** The file could change
  between the digest and the command's read, a contained command may not
  see it, and a verify would need the original place.
- **The run is about one subject, fixed by its first receipt.** One more
  place for the same fact and a second writer, as the change-base RFC found
  for a base on the run; and a run may rightly judge several things.
- **`--record` for everything.** A pull request is not a KB record, and
  writing one for each would put forge state in the KB.
- **A message that leaves through a delivery mode** is a candidate already:
  `deliver check` judges the payload that is posted, and `posted:<mode>`
  holds the step. `about_files` is for what is judged and not delivered.

## Evidence and tests

Kernel property tests beside `bound_record`'s. Integration tests:

- two subjects in one run, the older failed and the newer passed: every
  reader that names none is not met and names the failed one; a reader
  that names the newer is met and its done event lists the other;
- the same subject judged twice with two files, fail then pass: met, with
  the note on the run and the `earlier:` line;
- a reader that gives a file with other bytes reads `stale`;
- a withdrawal: the subject leaves the unnamed answer and keeps its row;
  it does not go stale when the tree moves; a later run about the subject
  spends it, and so does a receipt with the same `seq` as one it names;
  every subject withdrawn is owed and says so; each refusal;
- under `accept = ["satisfied"]`: a waiver of a subject is refused, a
  withdrawal is taken, and the gate still needs a pass;
- `gate waive` with no `--about` on a gate with a text name is refused;
  a waiver about one subject does not meet another;
- every refusal of `gate run`, each leaving no receipt and no local
  directory;
- a value holding `{gate}`, spaces, `#`, `;` and `$(…)` reaches the command
  as one unchanged argument (the command prints its `argv`);
- the copy changed by the command gives `unknown`;
- a secret-shaped text value and a secret's name are refused;
- `gate verify` with the copy present, with it gone and the file given, and
  with neither;
- a gate without the keys writes the same receipt bytes as before, and a
  gate with only files reads as one gate with one row;
- removing `about::bound` or `about::answer` from the shared judgment
  fails a test;
- `plan advance`, a `gates.met` rule and `kb check` print which subject is
  not met.

Proofs, unit and quality gates.

## Rollout

1. The kernel, its theorems, mutants and links, in the claims run of
   v0.6.0-dev.92
   ([#1214](https://github.com/writfold-dev/writfold/issues/1214)).
2. The keys, the placeholder, `--about` on `gate run`, `gate status`,
   `gate lines`, `gate verify`, `gate waive`, `plan advance` and `handoff
   check`, `gate withdraw`, the receipt, the shared judgment, the rows and
   the done event, the guide
   ([#1215](https://github.com/writfold-dev/writfold/issues/1215)). Same
   release, after 1.
3. `--about` on `handoff receive`. Not scheduled.

## Unresolved questions

None.

## Decision log

- 2026-12-24: drafted from field experience adopting the vocabulary on an
  existing kb.
- 2026-12-24: accepted, with the word `about` and one change to the draft.
  The draft let a reader that names nothing judge the newest receipt's
  value; that lets a failure about one thing go when the same gate passes
  about the next. Decided instead: the text values are the subject and the
  files are the state it was judged in; within a subject the newest valid
  receipt decides; a reader that names no subject needs every subject met
  and says which is not; a reader that names one records the name and the
  subjects not met; `gate waive --about` is in the first slice and no
  waiver stands without a value; a gate with only files has one subject.
- 2026-12-24: added with the acceptance, from the case the rule above
  leaves with no way out (a subject that can never pass, on a gate whose
  `accept` takes no waiver, before a reader that cannot name one): `gate
  withdraw --about`, a statement that takes a subject out of the question
  and meets nothing. Also: a rerun about the same subject with another
  file is shown, on the run and on the subject's row.
- 2026-12-24: changed while the kernel was built (#1214), status
  unchanged. A withdrawal names the receipts it saw by their digests and
  no longer the highest `seq`, because two writers can give two receipts
  one `seq`. `withdrawn` takes whether the statement is intact and bound,
  as `bound` does. `NoSubject` became `NoneYet` and `AllWithdrawn`.
  `unmet_is_named` is stated for a reader that names none, and
  `withdrawal_needs_another_met` was added.
