---
rfc: "2026-11-29-unresolved-is-not-no"
title: "An unresolved referent is not a `no`: a gate command that is not a program, an exit status that means the check did not run, a cited file that is not here"
status: accepted
implementation: partial
authors:
  - tknawara
created: 2026-11-29
updated: 2026-11-29
issue: "https://github.com/writfold-dev/writfold/issues/228"
milestone: "v0.6.0-dev.33"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: An unresolved referent is not a `no`

Amends [retained gate evidence](2026-11-24-retained-gate-evidence.md)
(`gate::outcome_kept`) and [gate evidence: binding and pins](2026-11-18-gate-evidence-binding-and-pins.md)
(`ground::moved`). It owns every diagnostic about a gate's `argv`: the
lint item first drafted in [run records](2026-11-29-run-records.md) moved
here when the two field-feedback plans of this date were groomed into
one (see "Grooming note").

The law and kernels land first, in two slices. `command::direct` lands
in v0.6.0-dev.33 (#228) and is wired there, because the defect it closes
is a false `pass`. `gate::answered`, the three-input `outcome` and
`ground::cited` land first in v0.6.0-dev.37 (#236), and the key, the
warnings and the flag are wired after that milestone's claims run (#238,
#239). A gate without the new key, with an `argv` that is a program, and
rows whose cited files are present read exactly as today.

## The law (calculus first)

**Existing law, three new instances, three small corollaries. No new
operation.** The law is law A/R's `Calculus.settle`
(`proofs/Calculus/Referent.lean`): a verdict stands only over a resolved
referent, and one that claims change only over a referent that could have
shown the opposite. Its laws: `settle_only_withholds`,
`unresolved_never_judged`, `change_needs_refutable`, `settle_refines`.

`gate.outcome` is already linked to it
(`gate_outcome_implements`, `proofs/Writfold/Conform/AdmissionGuard.lean:286`):
`settle Tri.words (!moved) true (endingTri e)`. The referent of a gate's
`pass` or `fail` is *the check's own answer about one subject*. Today
only a subject that moved unresolves it. Three more cases are the same
case, and none of them is under the law today:

| Case | Today, on `main@8ec04f20` | Under the law |
|---|---|---|
| The exit status is one the wrapper uses for "the check did not run" (127 from a shell) | `fail`: a `no` the checker never said (`gate.rs:64-74`) | unresolved: `unknown` |
| `argv` is not a program invocation (`&&` as an element, `!` as `argv[0]`) | the first program is given `&&` as text and its exit decides, **possibly `pass`**; a reserved word fails to start and reads `unknown` (`gate/exec.rs:59-72`) | no check exists to resolve: refused at the definition |
| A cover row cites a file of its run that is not in this clone | `cited evidence moved: … now unresolved`: a claim of change with nothing to compare (`gate/ground.rs:96-121`, `ground::moved`) | unresolved: `not here`, never `moved` |

New text, in `proofs/Calculus/Referent.lean` (the first two) and
`Knowledge.lean` (the third), each with the doc comment shown:

```lean
/-- Two reasons to withhold are one: a verdict stands only when neither
holds, whichever is asked first. -/
theorem settle_and (r₁ r₂ f : Bool) (w : W) :
    settle ws (r₁ && r₂) f w = settle ws r₁ f (settle ws r₂ f w)

/-- Withholding twice is withholding once. -/
theorem settle_idem (r f : Bool) (w : W) :
    settle ws r f (settle ws r f w) = settle ws r f w

/-- What the boundary gives refines to what it was given: it can lose a
verdict and never invent or reverse one (`settle_only_withholds`, in the
knowledge order). -/
theorem settle_below (r f : Bool) (w : W) : ws.refines (settle ws r f w) w
```

`settle_and` is what lets `gate.outcome` take a second reason beside
`moved` without a second law. `settle_below` is the honest statement of
`unknown_exit`: the key can turn a `fail` into `unknown`; it can never
turn anything into `pass`.

The refusal of a non-program `argv` is an admission, under the existing
`Calculus.Tri.all` (`all_eq_yes`; `all_eq_no`, "a refusal needs a
witness"): every element must be text a program can be given, and the
refusal names the element that is not.

### Kernels and links (`proofs/laws.toml`)

| Function | Today | After | Link theorem | Laws |
|---|---|---|---|---|
| `gate.outcome` | linked, `settle (!moved) true` | linked, `settle (!moved && answered) true` | `gate_outcome_implements` (restated) | `settle_only_withholds`, `unresolved_never_judged`, `settle_and`, `settle_below` |
| `gate.outcome_kept` | linked, `Tri.and` | linked, restated over the new `outcome` | `gate_outcome_kept_implements` (restated) | as today |
| `gate.answered` (new) | none | `[[out]]`: "membership of an exit status in the declared list (answered_spec); the `resolved` input of gate.outcome, linked through it" | | |
| `command.direct` (new) | none | linked, `Calculus.Tri.all` over "this element is text" | `direct_implements` | `all_eq_yes`, `all_eq_no` |
| `ground.cited` (new) | none | linked, `Calculus.settle` over the words `stands`, `moved`, `not-here` (`not-here` the unknown word, `moved` the one that claims change) | `cited_implements` | `unresolved_never_judged`, `change_needs_refutable` |
| `ground.moved` | `[[out]]`: "change detection, about no law of the core" | `[[out]]`, reason amended: "the comparison inside ground.cited, linked through it (moved_iff)" | | |

`LAW_COVERAGE` gains two judged functions and one declared out, and keeps
`remainder=0`. The laws page is regenerated in the same commit.
`command.direct` is linked in v0.6.0-dev.33 (#228); the other rows change
in v0.6.0-dev.37 (#236).

## Proof obligations

**Kernels** (`crates/writfold-core`, all in the Charon `start_from` list):

```rust
// gate.rs
/// Whether an ending is the check's own answer: an exit status the
/// definition lists in `unknown_exit` is not (its wrapper says the check
/// did not run). Every other ending is.
pub fn answered(ending: Ending, unknown_exit: &[i32]) -> bool;

/// As today, and `Unknown` when the ending is not the check's answer.
pub fn outcome(ending: Ending, subject_moved: bool, answered: bool) -> Outcome;
pub fn outcome_kept(ending: Ending, subject_moved: bool, answered: bool, kept: Kept) -> Outcome;

// command/mod.rs
/// What an `argv` that is executed directly, never by a shell, is.
pub enum Direct {
    /// A program and the text it is given.
    Program,
    /// `argv[0]` is a shell reserved word: nothing to execute.
    ShellWord,
    /// The element at this index is `&&` or `||`: a shell would chain two
    /// commands here; executed directly it is text for `argv[0]`.
    Operator(usize),
}
pub fn direct(argv: &[Vec<u8>]) -> Direct;

// ground.rs
pub enum Cited { Stands, Moved, NotHere }
/// A recorded reference compared with the present. `present`: the file
/// the row names is in this clone (always true for a reference that names
/// no file of the run).
pub fn cited(present: bool, now: Grounding, same_word: bool) -> Cited;
```

The reserved words `direct` refuses as `argv[0]`: `!`, `{`, `}`, `if`,
`then`, `else`, `elif`, `fi`, `do`, `done`, `while`, `until`, `for`,
`case`, `esac`, `in`, `function`, `select`, `[[`, `]]`. One table in
`writfold_core::command`; the guard reader's `KEYWORDS`
(`command/invoke.rs:11-13`, the list at `hooks.md:514`) is its opening
words plus `time`, and a test holds that. `time` is not refused: it is
also a program (`/usr/bin/time`). `;`, `|`, `&` and redirections are
never refused: they are legitimate text (`find … -exec ls {} ;`,
`cut -d | -f1`), which the reporting team's own first version learned.

**Theorems** (`proofs/Writfold/Gate.lean`, `Command.lean`, `Ground.lean`;
link theorems in `proofs/Writfold/Conform/`):

- `answered_spec`: `answered e L` is false exactly when `e = Exited c`
  for some `c ∈ L`.
- `outcome_spec`, `outcome_pass_iff`, `outcome_fail_iff`: restated with
  the third input (`pass` needs `answered`; so does `fail`).
- `empty_list_unchanged`: `outcome e m (answered e [])` is today's
  outcome for every ending. A definition without the key decides as
  before.
- `outcome_only_withholds`: the outcome is today's outcome or `Unknown`.
- `listed_exit_unknown`, `unlisted_exit_unchanged`: with `[127]` listed,
  exit 127 is `Unknown` and exit 128 is still `Fail`.
- `more_listed_refines`: listing more statuses changes an outcome only to
  `Unknown`.
- `kept_none_unchanged`, `kept_all_present_unchanged`,
  `kept_missing_never_pass`, `kept_never_promotes`,
  `kept_fail_stays_fail`: restated; the last now reads "a `Fail` of the
  three-input `outcome` stays `Fail`".
- `direct_spec` (the table); `direct_program_iff`: `Program` exactly when
  `argv[0]` is no reserved word and no element is `&&` or `||`;
  `operator_is_witness`: `Operator(i)` names the first such element;
  `semicolon_pipe_are_text`: `;` and `|` never change the answer;
  `sh_c_always_program`: `["sh", "-c", s]` is `Program` for every `s`, so
  the fix the refusal prints is always accepted.
- `cited_spec`; `absent_never_stands`; `absent_never_moved`: an absent
  file is never reported as change; `present_unchanged`: with the file
  present, `Stands` exactly when `moved(now, same_word)` is false, as
  today.

**Mutants** (each killed, each listed under "Caught by" on the laws page):

| Mutant | Breaks |
|---|---|
| `answered-ignores-list`: `answered` returns true | `answered_spec`, `listed_exit_unknown` |
| `answered-any-listed`: false whenever the list is not empty | `answered_spec`, `unlisted_exit_unchanged` |
| `outcome-ignores-answered` | `outcome_spec`, `gate_outcome_implements` |
| `kept-ignores-answered`: `outcome_kept` passes `true` on | `outcome_kept_spec` |
| `operator-first-only`: only `argv[0]` is compared with `&&`, `||` | `direct_spec`, `direct_program_iff` |
| `shell-word-anywhere`: a reserved word refused at any index | `direct_program_iff` |
| `semicolon-refused` | `semicolon_pipe_are_text` |
| `absent-reads-moved` | `absent_never_moved`, `cited_implements` |
| `absent-stands` | `absent_never_stands` |

The shipped `outcome-ignores-moved`, `outcome-any-exit-passes` and
`outcome-nonzero-unknown` keep their theorems, restated.

**Tested and unproved:** reading `unknown_exit` and its diagnostics; the
definition's canonical line; the receipt codec; the diagnostics for
`direct`'s two refusals; whether a recorded path is a file now (IO); the
lint sweep over cover rows.

**Referent, universe, site** (claims register rows to add):

| Word | Referent (chosen by) | Universe | Remainder printed as |
|---|---|---|---|
| `unknown` (a gate's outcome) | the check's own answer about one subject (the definition: `argv`, `unknown_exit`; the subject snapshot) | one evaluation | the ending, as recorded: `exit=127`, `timeout`, `signal`, `error` |
| `not here` (`!dangling`) | the file a cover row records for a reference, in this clone's work tree (the row's `path`) | every reference of the row that names a file of its run | a row that does not parse is `[invalid]`; a `runs/` that cannot be listed is `file.unlisted` |

## Summary

1. **`unknown_exit = [127]`** on a command gate names the exit statuses
   that mean "the check did not run". They read `unknown`; every other
   nonzero status stays `fail`. Default: none, so nothing changes.
2. **A gate `argv` that is not a program invocation is a definition
   error**: a shell reserved word as `argv[0]`, or `&&` or `||` as any
   element. The gate reads `[invalid]` at every reader, `gate run`
   refuses (exit 3, nothing written), and the message carries the fix:
   `argv = ["sh", "-c", "…"]`.
3. **A cover row whose cited file is absent** keeps its item out of
   `supported`, as today, and says `cited file is not here` instead of
   `cited evidence moved`. `kb lint` names every such row in the KB
   (`ref.absent`).

Nothing is added to what makes a gate met. Each change can only withhold
a verdict (`settle_below`).

## Motivation

From the reporting team's follow-up on v0.6.0-dev.31 (asks 2, 4, 5), each
claim checked against `main@8ec04f20`:

- "`argv` is executed directly", "never a shell string"
  (`gates.md:16`, `:26`): true. The definition parser checks only that
  each element is non-empty and its placeholders
  (`gate/def_class.rs:16-36`). `exec.rs:59-72` runs
  `Command::new(argv[0]).args(argv[1..])`.
- "A shell word or `&&` in `argv` records `unknown`": **half right, and
  the other half is worse.** A reserved word as `argv[0]` fails to start
  and is `unknown` with `could not run !: …`. An `&&` element is handed
  to `argv[0]` as an argument, and that program's exit decides:
  `argv = ["true", "&&", "cargo", "test"]` and
  `argv = ["echo", "ok", "&&", "false"]` exit 0 and record `pass`, and
  the second command never ran. Read from the code; no binary was run.
- "127 and 128 both read `fail`" *(inferred)*: true (`gate.rs:70`,
  `outcome_fail_iff`). The guide's own wrapper recipe exits 127 when its
  checker is not on `PATH` and says "the gate stays owed"
  (`gates.md:270`); it reads `failed`, where the same missing program
  named directly in `argv` reads `unknown`.
- A precedent is already proved: `vale::settle` reads Vale's exit 2 (a
  runtime or configuration error) as unusable, so `unknown`, through
  `Calculus.settle` (`vale_settle_implements`, mutant
  `vale-exit2-usable`). `unknown_exit` gives a team's own checker the
  same reading.
- A row whose reference file is absent: `ground.rs:121-136` finds no
  file, the reference resolves `unresolved`, `ground::moved` is true, and
  the item reads `stale` with `cited evidence moved: … was ok, now
  unresolved`. It never reads covered. No guide says so, and no verb
  lists such rows across runs: `kb check`'s gate row is the current run
  only, and `kb lint --records` reads the records a person writes, not
  run files (`defs/records.rs:1-6`).

Found while checking:

- **A decision outside the kernel:** a candidate gate's outcome is
  decided by its own `match` on the ending in `deliver/script.rs:68-104`,
  not by `gate::outcome`. Same table today; it moves onto the kernel
  here.
- **Receipts are re-judged on read:** `gate/receipt.rs:269` refuses a
  receipt whose stated outcome differs from
  `outcome_kept(ending, moved, kept)`. So the list a receipt was judged
  under must be in the receipt, or an `unknown` receipt with
  `exit_code: 127` would read `[invalid]`.
- `failed` and `unknown` are told apart by no admission: `handoff.rs:70-71`
  and `plan/judge.rs:60` treat them alike. Only `next:` lines differ.

## Behaviour

### `unknown_exit`

```toml
# .writfold/gates/plyrune.toml
argv = ["sh", "{gate}/plyrune-check.sh", "{artifacts}", "requirements/r1.md"]
timeout_seconds = 300
unknown_exit = [127]
```

- One to eight exit statuses, each 1 to 255, each once. `0` is refused
  (`key.range`: "exit status 0 is the pass"). Accepted on every gate that
  takes `argv` (mechanical, observed, candidate); `key.not-here`
  elsewhere.
- It joins the definition's canonical lines only when written
  (`unknown_exit=[127]`), so existing digests do not move. Adding or
  changing it makes that gate's earlier receipts `stale`, as any
  definition edit does. **No earlier receipt is re-read under the new
  list.**

```text
$ writfold kb gate run plyrune
gate plyrune [unknown] mechanical unknown exit=127 (listed in unknown_exit: the check did not run) at harbor-api@4be03f7897b6 … !unknown
  next: make the checker available, then writfold kb gate run plyrune
```

The receipt records the list it was judged under and the status as it
was: `"command": {…, "unknown_exit": [127]}`,
`"result": {"outcome": "unknown", "exit_code": 127, …}`. A reader checks
the stated outcome against the receipt's own list. `gate verify` re-runs
the recorded command under the recorded list.

### A command that is not a program

```text
error[value.shell]: `&&` is shell syntax, and argv is executed directly, never by a shell
 --> .writfold/gates/unit.toml:5:25
  |
5 | argv = ["cargo", "fmt", "&&", "cargo", "test"]
  |                         ^^^^ given to `cargo` as an argument; nothing after it runs
  |
  = help: run it through a shell: argv = ["sh", "-c", "cargo fmt && cargo test"]
  = note: with a shell, add unknown_exit = [126, 127]: a command the shell cannot find or run
          then reads unknown, not failed
```

The `note:` line is printed once `unknown_exit` exists (#238). In
v0.6.0-dev.33 the message ends at `help:`.

- The same error for a reserved word as `argv[0]`
  (`` `!` is a shell word, not a program ``), with
  `argv = ["sh", "-c", "! grep -rq TODO src"]`.
- There is one parser, so the refusal is at every entry point: `kb lint`,
  `gate run` (exit 3, nothing written), `gate status` and every reader
  (`[invalid]`, not met), a plan step that owes the gate, `deliver check`
  for a candidate gate, and a receiver's `handoff check`, which reads the
  policy's definitions. Proposals queue record calls, not gate
  definitions, so there is nothing to check at filing.
- Not refused: `;`, `|`, `&`, redirections, `time`, `[`, `test`. A
  builtin that is sometimes also a program (`cd`) and an `argv[0]` not on
  `PATH` stay warnings (below).
- To give a program the literal text `&&`, the same wrapper works:
  `argv = ["sh", "-c", "grep -rq '&&' scripts"]`.

### Two warnings: a builtin, and a name not on `PATH`

Diagnostics only. They decide no standing: a command that cannot start
still reads `unknown` (`gate.outcome`), and `kb lint` still runs no
command. The exit code is unchanged without `--deny-warnings`.

```text
warning[policy.argv-builtin]: `cd` is a shell builtin, not a program
 --> .writfold/gates/unit.toml:5:9
  = help: run it through a shell: argv = ["sh", "-c", "cd api && cargo test"], or set workdir
warning[policy.argv-not-found]: `cargo-nextest` is not on PATH on this machine
 --> .writfold/gates/unit.toml:5:9
  = note: PATH differs between machines; this is a warning
```

- The first is a fixed table of builtins that are not also programs
  (`cd`, `source`, `.`, `export`, `alias`, `eval`, `exec`, `set`,
  `unset`, `shopt`, `declare`, `local`, `let`, `ulimit`, `umask`,
  `wait`). It lives beside the lint in `writfold-kb`, because it is not
  a decision. `[[` is not in it: it is a reserved word, and an error.
- The second is a `PATH` lookup, skipped for a first element that holds
  `/` or a placeholder.
- `gate run`'s `unknown` receipt for a command that could not start
  carries the same help line.
- The codes are `policy.*`: every warning code on main is `policy.*` or
  `alias.*`.

### A cited file that is not here

```text
  item: errors [stale] 1 reference by agent; cited file is not here: runs/run-…/observed/20261111T000000Z-3fa2c1.json (recorded ok) @runs/run-…/covers/review.errors-….json:1 !stale !dangling
  next: commit that file where the row was written and pull it here, or cover the item again: writfold kb gate cover review errors supported REF… --by WHO
```

- The item's word stays `stale`, and the guide's table says so: "or a
  file it cites is not in this clone". The reference's standing word is
  `not-here` (was `unresolved`). `gate status` gains `dangling=N` in its
  trailer and JSON.
- `kb lint` without `PATH` also reads each run's cover rows, for one
  error:

```text
error[ref.absent]: this row cites a file of its run that is not here
 --> runs/run-20261111T090000Z-a1b2c3/covers/review.errors-20261111T000000Z-9c1d.json
  |
  = note: runs/run-20261111T090000Z-a1b2c3/observed/20261111T000000Z-3fa2c1.json
  = help: commit the file where the row was written; a row never stands on a file this clone lacks
```

  It reads files only, as `kb lint` does. `kb check`'s `definitions` row
  carries it.

### What an existing setup can notice

- After the calculus slice: nothing. Every golden is byte-identical;
  callers pass `answered = true` and `present = true`.
- **A gate definition with `&&`, `||` or a leading reserved word in
  `argv` becomes invalid.** Any invalid definition makes `gates.met` not
  met in that repository (`guard::gates_fact`), also for a run whose plan
  does not name the gate. The release note says this first, with
  "run `writfold kb lint` before upgrading".
- Two new warnings from `kb lint`: `policy.argv-builtin` and
  `policy.argv-not-found`.
- New key `unknown_exit`; new receipt field `command.unknown_exit` when
  the key is set; the outcome note on the status line.
- `cited evidence moved: … now unresolved` becomes `cited file is not
  here: …` for a row whose named file is absent; the flag `!dangling`;
  `dangling=N`; the error code `ref.absent`; the reference standing word
  `not-here` in JSON.

## Design

- `Definition` gains `unknown_exit: Vec<i32>`; `digest` adds its line
  when not empty, after `scope`.
- `gate/run.rs`, `gate/receipt.rs` (write and read), `gate/verify.rs` and
  `deliver/script.rs` call `gate::answered` and the three-input
  `outcome`. `deliver/script.rs` loses its own `match`.
- `gate/def_class.rs` `command` calls `command::direct` after the
  placeholder check and reports `value.shell` at the element's span.
- `gate/ground.rs`: a reference whose row recorded a `path` under the
  run, and whose file is not there, resolves with standing `not-here`;
  `checklist/judge.rs` calls `ground::cited` in place of `ground::moved`.
- The lint sweep is a new module beside `defs/lint_looks.rs`. It must not
  copy that module's `let Ok(runs) = read_dir(…) else { return
  Report::default() }` (`lint_looks.rs:18-20`): an unlistable `runs/` is
  a `file.unlisted` problem, never silence.

No protocol changes and no new file is written. No TLA+ model.

## Compatibility and reversibility

- An older binary refuses a definition with `unknown_exit` as an unknown
  key: the gate is `[invalid]` there.
- An older binary reads a receipt with `exit_code: 127` and outcome
  `unknown` as `[invalid]` ("its outcome disagrees with how the command
  ended"). Safe direction, never a pass, but the run then reads
  `gates.met` unmet on that machine. Roll the key out after every machine
  has the release.
- A definition this release refuses was never a working check. Its
  earlier receipts stay as filed.
- Removing `unknown_exit` restores today's reading for new receipts;
  receipts made under it turn stale.

## Alternatives

- **`unknown` receipts for a non-program `argv`, written without running
  anything.** It keeps the definition valid and fills runs with receipts
  of a check that cannot exist. A definition error is found once, by
  `kb lint`, before any run.
- **A warning for `&&` and `||`** (as the builtin lint). A warning leaves
  the false `pass` in place. A legitimate literal `&&` costs one `sh -c`.
- **Built-in exit classes** (126 and 127 always `unknown`). Writfold
  cannot know what an arbitrary program means by a status
  ([limits](../guide/assurance.md#limits)); the author can, and the list
  is in the digest.
- **A separate item state for a dangling row** (`unknown` beside
  `stale`). It ripples through `checklist::item`, the rollup, `watch` and
  JSON for no change in any admission. The word in the `why` and the flag
  carry it.
- **Refusing at `gate run` only** (as asked). A reader on another machine
  would still show the gate as an ordinary open obligation.

## Evidence and tests

- `lake build`, the axiom audit, the laws page, `LAW_COVERAGE`
  `remainder=0`; a claim for every theorem; the mutants above.
- `crates/writfold-kb/tests/gate_unknown_exit.rs`: 127 listed reads
  `unknown`; 128 reads `failed`; the receipt verifies; adding the key
  turns an earlier `fail` receipt `stale`, never `unknown`; removing the
  receipt's list makes it `[invalid]`.
- `kb_diagnostics`: `value.shell` for `&&`, `||`, `!`, `if`; none for
  `;`, `|`, `time`, `["sh", "-c", "a && b"]`. The two warnings with a
  fixture `PATH`; none for `argv = ["sh", "{gate}/x.sh"]` or
  `["./check"]`; `--deny-warnings` turns them into exit 2.
- `gate_checklist.rs`: delete a cited observation file; the item is
  `stale` with `!dangling`, the gate is not met, `gate cover` of a
  missing file is refused; `kb lint` reports `ref.absent`; an unlistable
  `runs/` is `file.unlisted`.
- A candidate gate golden is byte-identical after `deliver/script.rs`
  moves onto the kernel; removing the kernel call fails a test.
- Guides: [gates](../guide/gates.md), [errors](../guide/errors.md),
  [validation](../guide/validation.md), [json](../guide/json.md),
  [assurance](../guide/assurance.md) (two register rows), changes.md; the
  Plyrune recipe gains `unknown_exit = [127]`.

## Rollout

1. **v0.6.0-dev.33, #228:** `command::direct`, its link to
   `Calculus.Tri.all`, its theorems and mutants; the milestone's claims
   run; then `error[value.shell]` at the definition. The one change of
   that release an existing setup can notice.
2. **v0.6.0-dev.37, #236 (law and kernels):** `settle_and`, `settle_idem`,
   `settle_below`; `gate::answered`, the three-input `outcome` and
   `outcome_kept`; `ground::cited`; links, mutants, the laws page; the
   milestone's claims run. No behaviour change.
3. **v0.6.0-dev.37, #238:** `unknown_exit`, the two warnings, the `note:`
   line of `value.shell`, candidate gates on the kernel.
4. **v0.6.0-dev.37, #239:** the dangling row, its flag, `ref.absent`.

Steps 3 and 4, and the wiring half of step 1, touch no file under
`crates/writfold-core/` or `proofs/`.

## Grooming note

[Run records](2026-11-29-run-records.md), drafted the same day from the
same team's first report, first held "`kb lint` warns when `argv[0]` is a
shell builtin or is not on `PATH`". That item is here now, as the two
warnings above, so that one RFC owns what Writfold says about a gate's
`argv`: a reserved word and `&&` or `||` are errors decided by
`command::direct`; a builtin and a missing name are warnings that decide
nothing.

## Unresolved questions

1. **Owner, for review:** `&&`, `||` and a leading reserved word become
   errors, so an existing definition can turn invalid on upgrade.
   *Default: errors, announced first in the release note.*
2. Whether `gate verify` should also say when the present definition's
   list differs from the receipt's. *Default: no; a definition edit
   already reads `stale`.*

## Decision log

- 2026-11-29: drafted from asks 2, 4 and 5 of the follow-up field
  feedback on v0.6.0-dev.31, after checking each claim against
  `main@8ec04f20`. Accepted under the owner's standing acceptance of
  21 November 2026; not yet reviewed by the owner. Calculus first: one
  existing law (`Calculus.settle`) for the three cases, three corollaries
  added, kernels ahead of wiring. Changed from the asks: the refusal is
  at the definition, not at three verbs; `&&` was found to record the
  first program's verdict, not `unknown`; the dangling count is a lint
  error and a flag, not a `kb check` row of its own.
- 2026-11-29: groomed with the plan for the same team's first report.
  The builtin and `PATH` warnings moved here from `2026-11-29-run-records`
  (codes `policy.argv-builtin` and `policy.argv-not-found`; `[[` is an
  error, not a warning). The kernel work is two issues: `command::direct`
  with its refusal in v0.6.0-dev.33 (#228), because a false `pass` does
  not wait for the rest; the `settle` corollaries, `gate::answered` and
  `ground::cited` in v0.6.0-dev.37 (#236), wired there (#238, #239).
- 2026-11-29 (#223): implementation `partial`: `command.direct` and the definition error shipped with #228 (v0.6.0-dev.33); #236, #238, #239 are left (v0.6.0-dev.37).
- 2026-11-30: the kernels of the second slice landed (#236, v0.6.0-dev.37), no verb, key or output change: `gate::answered` (`[[out]]`, linked through `gate.outcome`), a third input to `gate::outcome` and `gate::outcome_kept` (callers pass `true`), and `ground::cited` linked to `Calculus.settle` by `cited_implements` (callers pass `present = true`). `settle_and` and `settle_idem` (in `Referent.lean`) are listed as derived in the mutants register: no definition of `settle` that only withholds breaks them; `settle_below` (in `Knowledge.lean`) is caught by `refines-up-to-unknown`. Six kernel mutants added, each calibrated.
