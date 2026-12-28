# Writfold

**Pick up where you left off.**

Writfold is a [coding agent for your terminal](https://writfold.dev/) with a
project memory in Git. Type `writfold`, sign in with `/login`, and work: it
reads, edits and runs commands in a sandbox, asks before it goes further, and
starts agents of its own.

It keeps your plan, checks and decisions as plain files in your repository.
A fresh session can see what changed, why you chose that approach and which
checks still apply.

**Writfold Core** is that memory alone, without the agent. It also works
under Claude Code, through its hooks.

> **Pre-release (`v0.6.0-dev.91.7.8`).** Built in public, for one person and their
> agents; formats and commands may still change. Linux x86_64 or WSL2.

Your files stay in your Git; Writfold has no server and no account of its
own. The agent talks to the model provider you sign in to. Core needs no
model at all: it writes files and reports what they say. Every answer names
the file and line it came from and says when that source has moved.

This is the [Writfold toolchain workspace](CONTRIBUTING.md#repository-map).
[Core](apps/writfold/) and the [agent](apps/writfold-agent/) are its two main programs.
A [separate crawler](docs/rfcs/2026-12-19-crawl-in-the-monorepo.md), `writfold-crawl`, is built and released as a second static binary beside `writfold`.

## Install

The installer brings `writfold`, the command you type, and the coding agent it starts; `--core` brings Core (the project memory and the Claude Code hooks) alone.

```sh
curl -fsSL https://writfold.dev/install.sh | sh
```

Or download [the static binary](https://github.com/writfold-dev/writfold/releases/download/v0.6.0-dev.91.7.8/writfold-x86_64-linux-musl)
and its checksum by hand; [Installing](docs/guide/install.md) has the steps,
the Claude Code plugin and building from source.

## In one minute

In a Git repository, start a run and commit its first checkpoint. No plugin
or gate definition is needed.

```sh
writfold kb init
writfold kb checkpoint --new-run --project demo-api --task "batch ledger writes" \
    --note "Next: tune the batch size."
git add inventory/assets/.gitkeep runs/
git commit -m "Checkpoint the ledger work"
```

After pushing and cloning, `writfold kb resume` explains which run it found.
Reading does not make it current. To choose another run, use `writfold kb
runs --open`, then `writfold kb resume ID --here` with its ID.

**Optional:** [define a gate](docs/guide/gates.md) called `unit` before
using `writfold kb gate run unit`. If a covered file changes, the handover
names the run to recheck, even when another run is current:

```console
gate unit [stale] … !stale
  why: changed in scope: src/ledger.rs
  next: writfold kb gate run unit --run run-20261101T090000Z-a1b2c3
```

## Learn more

- [A tour](docs/guide/tour.md): sourced answers, runs and plans, gates,
  your policy, delivery checks, guard rules, and what works today.
- [The guides](docs/guide/README.md), one page per area.
- [What is proved](docs/guide/assurance.md): the decisions are proved in Lean
  (`cargo tauten proofs` over `writfold-core` and `writfold-domain`),
  effects/boundaries/concurrency checked by [tauten 2.0](docs/writfold/tauten-adoption.md),
  the protocols model-checked in TLA+, and the limits.
- [Mission](docs/writfold/mission.md), [design](docs/writfold/design.md)
  and [RFCs](docs/rfcs/README.md).
- [News](docs/news/README.md): dated notes on direction, each saying what
  runs today and what is planned.

## Contributing

Work is tracked in [issues](https://github.com/writfold-dev/writfold/issues)
and [milestones](https://github.com/writfold-dev/writfold/milestones).
[CONTRIBUTING.md](CONTRIBUTING.md) says where to start and maps the
repository; [GOVERNANCE.md](GOVERNANCE.md) says who decides.

## Licence

Writfold and its companion website use the [MIT license](LICENSE), selected by Tarek Nawara on 2 November 2026. Third-party materials retain their original notices and licenses; this does not relicense bundled reference material or authorize publication of private playbook content.
