# Writfold agent · development console

The first screen is a **read-only inspector**, not a chat client yet. It
opens the [Core](../writfold/) handover for a run you name. No model,
provider credentials, tool calls, edits or separate installation of the
`writfold` executable are needed. Core may refresh its derived local index.
The [interactive design preview](https://writfold.dev/#terminal) shows
later stages, not the capabilities of this build.

Build the `writfold-agent` package in the [workspace](../../CONTRIBUTING.md).
From a subject checkout, point it at the directory containing
`inventory/assets/` and a run listed by `writfold kb runs --open`:

```sh
writfold-agent --kb "$KB" --run "$RUN"
writfold-agent --kb "$KB" --run "$RUN" --once
```

New project? [Start a run with Core](../../README.md#in-one-minute) first.
`--once` prints the packet and returns Core’s exit code, including **2**
when required information is missing. It does not change the current run.
In the console:

- `/packet`, `/plan` and `/gates` read the named run. A gap stays a gap.
- `/find TEXT` searches the KB. `/profile NAME` inspects the profile and its
  skills without preparing an invocation. These are project inspections,
  not proof of an agent having seen anything.
- Page Up/Down scroll the current result. Edit the next query while Core
  reads. Bracketed paste inserts text without submitting it. Escape clears
  the draft. Ctrl+C or `/quit` exits. No history file is written.

`cargo test -p writfold-agent` exercises the binary against a synthetic KB
and a real PTY. To check painted cells with an independent terminal emulator,
run `python3 -I apps/writfold-agent/tests/console.py /path/to/writfold-agent --tmux`
from the repository root with tmux installed. This uses a private socket and
a temporary KB. It isn't the [streaming latency qualification](../../docs/rfcs/2026-12-16-native-agent.md#the-first-screen).
