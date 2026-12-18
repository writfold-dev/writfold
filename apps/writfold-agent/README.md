# Writfold agent (development)

The native terminal of the harness. The inline terminal owns the screen; the
read-only inspector console and `ratatui` are gone (#494). No separate
installation of the `writfold` executable is needed. The
[interactive design preview](https://writfold.dev/#terminal) shows later
stages, not the capabilities of this build.

Build the `writfold-agent` package in the [workspace](../../CONTRIBUTING.md).
To print Core's handover packet for a run listed by `writfold kb runs --open`:

```sh
writfold-agent --kb "$KB" --run "$RUN" --once
```

## The harness demo (mocks only)

```sh
writfold-agent --demo          # plays in the terminal; q, Esc or Ctrl+C leaves
writfold-agent --demo --once   # prints the same transcript as plain text
```

`--demo` plays one canned session through the [harness scaffold](../../docs/rfcs/2026-12-18-harness-machinery.md):
the engine, the site catalogue, the presentation model and an inline
terminal surface. The model, the tools and the policy are **mocks**. It
reads no project, calls no provider and runs no command, and the two
refusals it shows come from a table in the mock, not from Writfold's
guards. It exists to exercise the machinery, not to show a capability.

`--once` prints the packet and returns Core's exit code, including **2**
when required information is missing. It does not change the current run.

`cargo test -p writfold-agent` exercises the binary and the scaffold. To
check painted cells with an independent terminal emulator, run
`python3 -I apps/writfold-agent/tests/inline.py /path/to/writfold-agent`
from the repository root with tmux installed.
