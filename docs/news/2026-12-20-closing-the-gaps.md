# Closing the gaps: flows, a skill loaded by its bytes, and no silent guard

*20 December 2026*

Agent flows run under Claude Code hooks fail most often through gaps, not
wrong answers. A skill that should have loaded never did. A guard that should
have fired was never registered. A shell one-liner wrote a file that no rule
saw. Field experience running such flows showed the same gaps again and
again. Five milestones of work went into closing each of them in Core and in
the harness, law first. They are all in v0.6.0-dev.81.

## What runs today

- **A flow is a file.** `.writfold/flows/<id>.toml` lists what must hold
  before a tool runs and before the agent stops. Each row compiles to a rule
  that can only refuse, never allow. `writfold kb flow show` prints what the
  rows mean and what they are scoped to, and `--check` fails when the text
  and the rules disagree.
- **A skill is loaded when its bytes were read.** A failed call is not a
  load. A skill edited during the session has to be loaded again.
- **A guard cannot fail quietly.**
  - `writfold kb guard selftest` runs the registered hooks against probes. Session start runs it again when something changed.
  - Every hook site leaves a mark, so a missing one is a reported hole.
  - The guard log names an enforcing rule that never matched.
- **The command reader looks inside wrappers.** It reads `bash -c`, `sh -c`,
  `eval`, `$(...)` and `find -exec`. It reports a file that a shell command
  wrote wherever a write rule applies.
- **Stop rules know who did what.** They judge the agent that is stopping and
  count blocks per actor. They can be limited to turns that touched what
  they cover.
- **The same rules hold in the harness.** Every one of these features has a
  fixture row that runs on both hosts, Claude Code and `writfold-agent`.

## The harness

`writfold-agent` is now a release asset beside `writfold`. Start it with
`writfold-agent --kb DIR --run RUN --model openai`, then type `/login` to
save an OpenAI API key (or set `OPENAI_API_KEY`). [The harness guide](../guide/harness.md)
covers the rest: subagents, the decision box, the tools and resuming a
session.

## Install

```sh
curl -fsSL https://writfold.dev/install.sh | sh
```

The release notes are in [changes.md](../guide/changes.md#v060-dev81).
