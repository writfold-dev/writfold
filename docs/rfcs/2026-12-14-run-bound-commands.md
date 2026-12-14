---
rfc: "2026-12-14-run-bound-commands"
title: "Keep the displayed run in the next command"
status: accepted
implementation: complete
authors:
  - tknawara
created: 2026-12-14
updated: 2026-12-14
issue: "https://github.com/writfold-dev/writfold/issues/420"
milestone: "v0.6.0-dev.76"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Keep the displayed run in the next command

## Proof obligations

Do not change the selection, admissibility or write rules. The recorded
proofs at dev.74 cover the decisions used here:

- `pointer::level` and `open` implement `Calculus.resolve` (`level_implements`,
  `open_implements`); `session_decides`, `tree_decides`, `shared_alone` and
  `ended_not_skipped` give precedence without skipping a set pointer.
- `guard::require::run_current` (`run_current_met_iff`,
  `run_current_implements`) is the existing check used by explicit attachment.
  `pointer::writes` (`writes_spec`, `writer_reads_its_run`,
  `other_session_undisturbed`) determines which local pointers to write.

These statements do not prove that a formatted command names the record
whose gate is shown. That binding, shell quoting, index lookup, existing
fallback ordering, CLI parsing, watch display and filesystem effects are
integration-tested. No new kernel, law, format or effect. Changing which
run wins, including preferring open over a newer closed project run, would
be a separate proof-first change.

## Problem

A clone contains the tracked runs but not the author's current pointer.
`resume` can find a run while `gate run` cannot. Worse, a user inspecting
A by name while B is current can copy a command from A and record its
receipt in B. The pointer could even change after the answer was printed.

## Behaviour

- Explain the existing `resume` choice: explicit name, local pointer,
  newest project activity (possibly closed), then newest non-closed run.
  A read does not attach. For an open run show how to opt in with
  `writfold kb resume ID --here`. For a closed run point to `runs --open`;
  do not silently substitute another run or reopen this one.
- In the same KB and subject repository, run-scoped `next` and draft
  confirmation commands in resume, gate, plan and delivery rows carry the
  resolved `--run ID`, even when already current. Bind both parts of an
  observation followed by a checklist cover. A refused waiver must also
  name that run in its suggested alternative. Use the same rendered command
  in text, JSON, packet budgeting and watch, not a second TUI selection.
  A proposal already has its own ID. Instructions to define a gate or read
  a file are not run writes. This does not bind the caller's environment,
  project checkout, or arbitrary commands in authored notes.
- Keep the existing write path. An explicit target is not permission to
  write a closed or missing run. Only a requested action changes state.
  Start the README example with `kb init`; a `unit` gate is optional and
  must actually have been defined.

## Alternatives and verification

Attaching during a read would change the next unrelated write. Omitting
`--run` for a matching pointer is unsafe once it moves. Test a fresh Git
clone with two open runs, a newer closed run, then a different pointer.
Execute the rendered command, compare all run histories, check `--here`
and the closed refusal, and compare text, JSON and `watch --once`.

### Lossless rendering and attachment

The local pointer codec is line-based. A name that cannot be encoded and
read back unchanged must not produce a suggested attachment or a partial
pointer write. Test this with a second run named by the first line. Check
option-shaped arguments against the actual CLI, and check delivery as well
as gate waiver remedies. On the interactive watch copy screen, test the
terminal cells: if an argument or command would be clipped or misquoted,
show guidance instead of a different executable command. These are codec
and display checks, not a different choice of run.

## Decision log

- 2026-12-14: Accepted under standing owner policy for #420. Keep selection
  and write rules fixed; expose the choice and carry its identity.
- 2026-12-14: Implemented in the row constructors. The CLI regression in
  `apps/writfold/tests/kb_run_target.rs` executes the two printed commands
  against a real second clone and compares all three run directories.
- 2026-12-14: Release review extended the binding checks to pointer
  round-trips, delivery remedies and the interactive terminal buffer.
