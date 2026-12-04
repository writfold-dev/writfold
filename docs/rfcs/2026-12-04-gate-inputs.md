---
rfc: "2026-12-04-gate-inputs"
title: "Gate `inputs`: declared checker files and directory membership in the definition digest"
status: accepted
implementation: in-progress
authors:
  - tknawara
created: 2026-12-04
updated: 2026-12-04
issue: "https://github.com/writfold-dev/writfold/issues/116"
milestone: "v0.6.0-dev.69"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Gate `inputs`

A candidate receipt, or any gate receipt, must go stale when the rules that
evaluated it change, even when the bytes it judged stay the same. Today a
definition's digest covers its own text, its `instructions` file and the
files its `argv` names through `{gate}/…`. A checker's configuration
(a `.vale.ini`, a styles tree, a dictionary, a rubric) is not covered unless
the command names each file, and directory membership (a rule added or
removed) is never covered. This is the generic slice of
[#116](https://github.com/writfold-dev/writfold/issues/116): the draft RFC
on PR #120 (`2026-11-24-candidate-check-inputs`) stated the semantics; this
one decides the key, the law and the contract, theorems first. It reuses
#132's inventory rules (`prose.vale`'s tree: every regular file by path and
SHA-256, a symbolic link or a partial listing refuses) and the premise
round's capture discipline (#326).

## Proof obligations (calculus first)

### The law

Law I, `proofs/Calculus/Inputs.lean` (plain Lean, a doc comment on each):

- `inputsRead listed members = Tri.all ((listed ++ members).map readTri)`:
  the inputs read whole when every declared input was listed and every
  member read. A flag that does not hold is `unknown` (law U), never `no`.
  Theorems: `inputs_read_iff`, `unread_input_unknown` (one unread input or
  member is `unknown`: never an empty inventory, never a claim of change),
  `no_inputs_read`.
- `inputsHeld wholeAfter paths digests pathsAfter digestsAfter`: the inputs
  held across a run when they read whole again with the same members and
  the same bytes (`yes`); another membership or other bytes is `no`;
  inputs that no longer read are `unknown`. Theorems: `inputs_held_iff`,
  `membership_drift_not_held`, `config_drift_not_held`,
  `unread_after_unknown`.
- `inputsSettle moved answered held w`: a run's word is `settle`d,
  resolved only when the subject did not move, the ending is the check's
  answer and the inputs held. Theorems: `inputs_unheld_never_passes`,
  `inputs_held_refines`.
- `aboutInputs sameText read recorded present`: a result is about the
  present definition only when its text is the same, the inputs read whole
  and the inventory it was made under is the present one. Theorems:
  `about_inputs_iff`, `inputs_moved_never_current` (an old result never
  reads as a present one once a member moved), `unread_inputs_never_current`,
  `no_inputs_about` (a gate without inputs is judged as before).

### Kernels

`writfold_core::gate::input`, translated whole:

| Function | Decides | Linked to |
|---|---|---|
| `every(flags)` | every flag holds | declared out: the flags of `inputsRead` |
| `whole(listed, members)` | the inputs bind | `Calculus.inputsRead` |
| `held(paths, digests, paths_after, digests_after, whole_after)` | the inputs held across a run | `Calculus.inputsHeld` |
| `outcome(ending, moved, answered, kept, held)` | a command's outcome under its inputs | `Calculus.inputsSettle` (with `keptTri`, as `outcome_kept`) |

`aboutInputs` has no kernel of its own: the comparison is the definition
digest's, decided by the proved `gate::evidence` and every reader that
compares a recorded definition digest. That the digest changes exactly when
an input's membership or bytes change is the canonical form plus SHA-256,
tested and in the trust base.

### Theorems over the translation

`proofs/Writfold/GateInput.lean`: `every_spec`, `whole_spec`,
`gate_input_unlisted_never_whole`, `gate_input_unread_never_whole`,
`held_spec`, `gate_input_membership_drift`, `gate_input_config_drift`,
`gate_input_unread_after`, `outcome_spec`, `gate_input_moved_never_pass`,
`gate_input_held_refines`, with totals. Links:
`gate_input_whole_implements`, `gate_input_held_implements`,
`gate_input_outcome_implements` (`proofs/Writfold/Conform/Input.lean`).

### Mutants

Kernel (`proofs/mutants.py`): `input-whole-ignores-members` (unreadable
scope), `input-whole-ignores-listed`, `input-every-skips-last`,
`input-held-ignores-bytes` (config-only drift),
`input-held-ignores-membership` (membership-only drift),
`input-held-ignores-unread`, `input-outcome-ignores-held` (the capture
race), `input-outcome-held-unknown`. Core (`laws/core_mutants.py`):
`inputs-read-ignores-members`, `inputs-unread-is-no`,
`inputs-held-ignores-membership`, `inputs-held-ignores-bytes`,
`inputs-held-unread-no`, `inputs-settle-ignores-held`,
`inputs-settle-held-withholds`, `about-inputs-ignores-inventory`,
`about-inputs-ignores-read`, `about-inputs-absence-invalid`.

### Tested and unproved

Listing a directory, following (or refusing) symbolic links, hashing, the
caps, the canonical digest lines, the fault text, the second read after the
command and the note. `crates/writfold-kb/src/gate/inputs_tests.rs` and
`crates/writfold-kb/tests/gate_inputs.rs`.

## Behaviour

```toml
schema = "writfold-gate/1"
id = "prose"
version = 1
class = "mechanical"
argv = ["sh", "{gate}/prose/check.sh", "{candidate}"]
subject = "candidate"
timeout_seconds = 60
inputs = ["prose/vale.ini", "prose/styles/"]
```

- `inputs` is an optional key of `mechanical` and `observed` gates, of a
  repository or a candidate: 1 to 16 paths relative to the definition's
  directory (what `{gate}` expands to: `.writfold/gates/` of the KB root or
  of the repository). A trailing `/` names a directory, bound with its
  whole tree. The order written is not part of the gate. Any other class
  refuses the key (`key.not-here`).
- When the definition is read, every member is listed and hashed. A file
  entry follows the rules of `{gate}/…` (its real path must stay inside the
  directory); inside a directory, a symbolic link or anything but a regular
  file is a member that does not read. Over all inputs at most 2000 files
  and 8 MiB (#132's caps); past them the inventory is not listed.
- The definition digest gains, only when the key is written, the line
  `inputs=<json>` and one line per member, `input=<entry> <path> <sha256>`.
  A definition without the key keeps its digest. Editing a member's bytes,
  adding, removing or renaming one changes the digest; so every receipt,
  statement, cover row, delivery receipt and plan pin made under the old
  definition is stale in every reader. Restoring the bytes makes it current
  again; nothing is relabelled.
- Inputs that do not read whole make the definition refused:
  `error[file.unreadable]` at the entry, `input prose/styles/ is not a
  directory beside the definition: inputs that do not all read bind
  nothing, so this gate is never met here`. The gate reads `[invalid]`
  (owed) in `gate status`, `kb lint` and every reader; `gate run` and
  `deliver check` refuse and run nothing. An empty directory that exists is
  an empty inventory; a missing one is never.
- After the command exits, `gate run` and `deliver check` read the inputs
  again. Inputs that did not hold (another member, other bytes, no longer
  whole) make the outcome `unknown`, `result.subject_moved` true, with the
  note `an input changed while the command ran (…): the outcome is
  unknown`.

### The snapshot contract: observed input

The checker is handed nothing new: it reads its files where they are, as
before. A bound inventory says the inputs had these members and bytes when
the definition was read before the command, after it, and (on every later
read) now. It does not say the checker read them, read only them, or read
them at those bytes: an edit reverted while the command ran is not seen.
Handing the checker a private copy (an `{inputs}` placeholder over a
capture), which would support an exact-run claim, is not built; the stronger
contract is refused here rather than claimed from before and after hashes.
Tool identity is not bound: as #116's triage of 24 November says, the
pinned-version check belongs in the wrapper, whose bytes the definition
already binds through `{gate}/…` (and may bind as an input).

## Design

The inventory is part of the definition, not of the receipt, so that every
consumer of the definition digest (gate receipts, statements and cover rows,
delivery receipts, plan pins, `policy` identity, `handoff check`) is covered
by one change, as the issue's acceptance asks. The price is that every read
of a definition lists and hashes its inputs; the caps bound it. A receipt
does not record the inventory: the definition digest it records is the
binding, and `why:` says the definition changed.

## Compatibility and reversibility

Only a definition that writes `inputs` changes digest. No receipt format
changes. An older binary refuses the key (`key.unknown`), so a definition
with it reads `[invalid]` there: roll it out after every machine has the
release. Removing the key restores the old digest.

## Alternatives

- Inputs as pins recorded in the receipt, judged like premises: names the
  member that moved, but reaches only gate receipts; delivery receipts, plan
  pins and the policy identity would each need wiring. Declined for this
  slice.
- An unreadable input as a definition that parses with a withheld digest:
  every reader would need to tell "withheld" from "changed". Declined: the
  existing `[invalid]` path is already owed everywhere.

## Evidence and tests

`gate_inputs.rs` replays config-only drift, membership-only drift and a
rename (stale, then satisfied on restore), an unrelated file (no change),
a missing input (refused, nothing run), an edit while the command runs
(`unknown`), the class restriction, and a candidate check going stale in
`deliver status` on a rule edit.

## Rollout

v0.6.0-dev.69. The repository's own `.writfold/gates/` do not declare
`inputs`, so their digests and receipts are unchanged.

## Unresolved questions

- A captured copy for an exact-run claim (`{inputs}`), and `gate verify`
  comparing the inputs it re-runs under: not built.
- A `why:` naming the member that moved needs the inventory in the receipt.

## Decision log

- 2026-12-04: accepted under standing acceptance (owner, 21 November 2026)
  and built in v0.6.0-dev.69 (#116): the key, law I with its theorems and
  mutants first, the observed-input contract, unread inputs refuse the
  definition.
