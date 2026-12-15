# Writfold

**Deterministic agent work that resumes where it stopped.**

Writfold keeps a coding agent's plan, checks and decisions as plain files in
Git. What is done, what is still owed and whether a check still holds are
computed from those files, the same on every machine, so a fresh session on
any machine reads a short brief and carries on.

> **Pre-release (`v0.6.0-dev.79.1`).** Built in public, for one person and their
> agents; formats and commands may still change. Linux x86_64 or WSL2.

No server, no account, no model: Writfold writes files and reports what they
say. Every answer names the file and line it came from and says when that
source has moved.

This is the [Writfold toolchain workspace](CONTRIBUTING.md#repository-map).
The [KB and watch binary](apps/writfold/) is the only application you need.
A [separate crawler](docs/rfcs/2026-12-10-fetching-outside-the-binary.md) is planned, not shipped.

## Install

```sh
curl -fsSL https://writfold.dev/install.sh | sh
```

Or download [the static binary](https://github.com/writfold-dev/writfold/releases/download/v0.6.0-dev.79.1/writfold-x86_64-linux-musl)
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
  your policy, delivery checks, guard rules, `writfold watch`, and what works
  today.
- [The guides](docs/guide/README.md), one page per area.
- [What is proved](docs/guide/assurance.md): the decisions are proved in Lean,
  the protocols model-checked in TLA+, and the limits.
- [Mission](docs/writfold/mission.md), [design](docs/writfold/kb-v1-design.md)
  and [RFCs](docs/rfcs/README.md).

## Contributing

Work is tracked in [issues](https://github.com/writfold-dev/writfold/issues)
and [milestones](https://github.com/writfold-dev/writfold/milestones).
[CONTRIBUTING.md](CONTRIBUTING.md) says where to start and maps the
repository; [GOVERNANCE.md](GOVERNANCE.md) says who decides.

## Licence

Writfold and its companion website use the [MIT license](LICENSE), selected by Tarek Nawara on 2 November 2026. Third-party materials retain their original notices and licenses; this does not relicense bundled reference material or authorize publication of private playbook content.
