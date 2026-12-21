# Install it, type `writfold`, sign in

*21 December 2026*

Until now, starting the terminal agent took a knowledge base path, a run ID
and a model flag. That was fine for tests and too much for anyone trying it.
v0.6.0-dev.82 cuts it to three steps:

```sh
curl -fsSL https://writfold.dev/install.sh | sh -s -- --agent
writfold
```

Then type `/login` inside the session and paste an OpenAI key, or set
`OPENAI_API_KEY` before you start.

## What happens when you type `writfold`

With no arguments, `writfold` hands over to `writfold-agent`. The CLI still
doesn't depend on the agent: if the agent isn't installed, `writfold` prints
its help and the one command that installs it.

The agent keeps its notes in `~/kb`, which it creates the first time. To keep
a project's notes somewhere else, put `kb = "path"` in that project's
`.writfold/kb.toml`. `--kb` still overrides both.

It carries on the run you were in. If no run is open, it starts one. If
several are open and none is current, it lists them and asks you to pick one
with `--run`, so it never guesses which piece of work you meant.

The first line it prints says which knowledge base and run it picked, so you
can always see where it's writing.

The layout now fills the terminal, however wide, and redraws when you resize.

## Also in this release

- The installer takes `--crawl` too, for the web crawler. Every binary is
  checked against its release checksum before anything is installed.
- The detailed harness mocks moved off the website into
  [docs/design](../design/README.md), with the design rules and the palette.

The [release notes](../guide/changes.md#v060-dev82) list what a setup could
notice. The [harness guide](../guide/harness.md#starting-it) has the details.
