# Four acts: every published tool of four harnesses

> **Dated:** 2026-12-31. **Sources:** Writfold's current harness and Core
> surface (`docs/rfcs/2026-12-26-harness-calculus.md`, checked 2026-12-31), and
> the published tool documentation of Claude Code, opencode, pi, and Codex read
> on 2026-12-26 (Claude Code's tools reference and Code Mode page; opencode's
> tools page; pi's package documentation; for Codex, community references to its
> source). The tool lists below are checked again at each release that touches
> this page.

Harnesses are usually compared by counting tool names: four in pi, nineteen in
opencode, sixty in Claude Code. The harness calculus
(`docs/rfcs/2026-12-26-harness-calculus.md`) measures harnesses over effects
instead: **two sorts of thing** and **four acts**.

- **Cells** hold values (files in a work tree, Git refs, KB records, and the
  judge's own books). Two acts touch cells: **`look`** (read with digest and
  accounted remainder) and **`change`** (compare preimage, swap, frame, exact).
- **Workers** act and answer (a process in a sandbox, an unboxed process, a
  declared checker, a child agent, the operator, the outside). Two acts touch
  workers: **`start`** (judged before starting, started once, result released
  once) and **`tell`** (fixed bytes judged before sending, told once), together
  with **`wait`** and **`stop`** on what was started.

**Thesis and refutation.** The four-act world is a thesis, not a theorem, in the
same sense as Church's thesis. Its evidence is the two tables below: none of the
published tools across Writfold, Claude Code, opencode, pi, and Codex requires a
fifth act; every gap names a missing store or worker row rather than a missing
act. A tool whose effect or observation could not be defined from `look`,
`change`, `start`, and `tell` over cells and workers even after adding the
missing store or worker row — because it required a fifth act with laws of its
own — would refute the thesis.

## Writfold's tools in four acts

Checked against Writfold's current surface on 2026-12-31.

| Tool | Act and sort | Notes | Source date |
|---|---|---|---|
| `read` | `look` at a file, or at `agent:<path>` | Returns bytes or lines with digest, coverage, and remainder | 2026-12-31 |
| `search` | `look` at a set of files | Returns matches with accounted remainder | 2026-12-31 |
| `skill` | `look` at a declared skill | The ledger line is written by the host performer | 2026-12-31 |
| `kb` (reading verbs) | `look` at KB records | 13 read-only Core verbs | 2026-12-31 |
| `kb stale`, `kb check` | `look` at records, plus `start` (`judge`) for each held checker | Core starts each declared checker and binds its receipt | 2026-12-31 |
| `kb gate run` | `start` (`judge`) | Runs the gate's checker in a box; host writes the receipt | 2026-12-31 |
| `deliver` | `start` (`judge`) of an existing candidate | Checks a prepared delivery candidate against its mode | 2026-12-31 |
| `edit` (`before`/`after`, `edits`, `create`) | `change` of one file | Splice against a held view, or create over absence | 2026-12-31 |
| `commit` | `look` at named paths against tip, then `change` of a ref | Two operations: plan the file set, then advance the ref | 2026-12-31 |
| `worktree` | `change` of refs and of a tree | Creates a new branch and worktree folder | 2026-12-31 |
| `forward` | `change` of a ref | Fast-forwards a branch tip against its preimage | 2026-12-31 |
| `adopt` | `change` of parent files | Applies a child's tree changes against the shared base | 2026-12-31 |
| `kb plan`, `kb checkpoint` | `change` of KB records | Written through Core's write lock | 2026-12-31 |
| `report` | `change` of a local report record | Drafts on this machine; sending stays the operator's act | 2026-12-31 |
| `run` | `start` (`exec`) | Process in a box; with `outside: true`, a process without a box | 2026-12-31 |
| `task` | `wait` / `stop` on a started background process | Controls background tasks started by `run` | 2026-12-31 |
| `spawn` | `start` (`spawn`) of a child agent | With `tree: own`, a `change` (branch + folder) then `start` | 2026-12-31 |
| `compose` | bounded term of `look` operations | Host steps each look through the judge; credits no `saw:` witness | 2026-12-31 |
| `web` | `tell` the outside an address, with an answer | Up to 5 cross-origin redirect hops in open; with an attached store, a `change` of records | 2026-12-31 |
| `publish`, `push` | `tell` (`emit`) the outside | Fixed bytes or local branch judged before sending, once | 2026-12-31 |
| `mail` | `tell` a child or parent agent | Data carrying no authority, queued for the recipient's next request | 2026-12-31 |
| `ask` | `tell` the operator (`ask`), with one answer | Operator answers once to the exact question shown | 2026-12-31 |

Core's other command-line verbs fit the same four acts:

- `record`, `cite`, `observe`, `propose`, `status --set`, `init`, `handoff`,
  and `agent prepare` are **`change`** of KB records.
- `proposals accept`, `gate waive`, `gate attest`, and `plan skip` are the
  operator's **`change`** of KB records (a model's write never counts as the
  operator's).
- `repos`, `policy`, `vocab`, `lint`, `export`, `checker`, `catalog`,
  `reports`, and `flow` are **`look`** at KB records.
- `index` rebuilds the derived SQLite index that `look` reads and changes no
  cell of the world.
- `hook` and `guard` are the judge itself and are never a tool.

## Published tools of four harnesses in four acts

Read from the published documentation of Claude Code, opencode, pi, and Codex on
2026-12-26. "Definable" means definable by a term over the four acts and
Writfold's stores once the companion calculus RFCs (multi-file `change`,
background tasks, and pictures as content) are built.

| Tool | Harness | Act and sort | Definable | Source date |
|---|---|---|---|---|
| `Read`, `read` | Claude Code, opencode, pi, Codex | `look` at a file | yes | 2026-12-26 |
| `Glob`, `Grep`, `glob`, `grep`, `find`, `ls` | Claude Code, opencode, pi | `look` at a set of files | yes | 2026-12-26 |
| `Edit`, `edit` | Claude Code, opencode, pi | `change` of a file (splice) | yes | 2026-12-26 |
| `Write`, `write` | Claude Code, opencode, pi | `change` of a file (whole file over a view or absence) | yes, with whole-file put | 2026-12-26 |
| `apply_patch`, `patch` | Codex, opencode | `change` of several files (add, update, move, delete) | yes, as a prefix on a file tree (neither is a file-system transaction) | 2026-12-26 |
| `NotebookEdit` | Claude Code | `change` of a JSON file (splice) | yes | 2026-12-26 |
| `Bash`, `shell`, `bash` | Claude Code, opencode, pi, Codex | `start` (`exec`) in a box, or without a box | yes | 2026-12-26 |
| `Bash` (background), `Monitor`, `write_stdin` | Claude Code, Codex | `start` (`exec`) with `wait`, `stop`, and `tell` | `wait`/`stop` with tasks; **missing row: `tell` to a process** | 2026-12-26 |
| `TaskStop` | Claude Code | `stop` on a started worker | yes, with tasks | 2026-12-26 |
| `Agent`, `subagent`, `Workflow` | Claude Code, opencode | `start` (`spawn`), or a term of spawns | yes | 2026-12-26 |
| `SendMessage`, `ListAgents` | Claude Code | `tell` an agent; `look` at agents | yes within one session; **a second session is beyond a row** | 2026-12-26 |
| `AskUserQuestion`, `question` | Claude Code, opencode | `tell` the operator (`ask`) | yes | 2026-12-26 |
| `EnterPlanMode`, `ExitPlanMode` | Claude Code | scope bound holding no `change`, then `ask` | yes, as a scope | 2026-12-26 |
| `TodoWrite`, `TaskCreate` and kin, `update_plan` | Claude Code, Codex | `change` of session records | yes | 2026-12-26 |
| `EnterWorktree`, `ExitWorktree`, `worktree_*` | Claude Code, opencode | `change` of refs and a work tree | yes | 2026-12-26 |
| `WebFetch`, `webfetch` | Claude Code, opencode | `tell` the outside an address, with an answer | yes | 2026-12-26 |
| `WebSearch`, `websearch`, `web_search` | Claude Code, opencode, Codex | `tell` the outside a query, with an answer | row exists; **missing route** unless the operator names a search service | 2026-12-26 |
| MCP tools, resources, and events | Claude Code, opencode, Codex | `tell` an outside service with model arguments, with an answer | row exists; **missing route** (only candidate publishing exists today) | 2026-12-26 |
| `LSP` | Claude Code | `tell` and `wait` on a long-lived process | **missing row: `tell` to a process** | 2026-12-26 |
| `Skill`, `skill` | Claude Code, opencode | `look` at a skill | yes | 2026-12-26 |
| `view_image`, `generate_image` | Codex, opencode | `look` returning a picture; `start` (`exec`) producing one | yes, with pictures as content | 2026-12-26 |
| `browser`, computer use | opencode, Claude Code | device looked at and acted on | **missing row: a device** (no box, no preimage; only an unboxed process) | 2026-12-26 |
| `CronCreate`, `ScheduleWakeup`, `RemoteTrigger` | Claude Code | timer starting a term later, locally or in a cloud | local: `wait` with a wake; **cloud is beyond a row: another machine** | 2026-12-26 |
| `PushNotification`, `SendUserFile`, `Artifact`, `CodeHost` | Claude Code | `tell` (`emit`) the outside | yes, through an operator-named route | 2026-12-26 |
| `REPL`, `execute` (Code Mode) | Claude Code, opencode | a term written as a program | a term (see `docs/rfcs/2026-12-26-terms-before-a-guest.md`) | 2026-12-26 |

### What is missing: rows vs. changes to the laws

Nothing in the four tool lists requires a fifth act. Every uncovered tool falls
into one of two categories:

1. **Missing rows (no law changes):**
   - **`tell` to a process** — speaking to a long-lived process such as a
     language server (`LSP`) or interactive terminal (`write_stdin`).
   - **External routes that answer** — web search and MCP servers. The outside
     worker row already exists (`web`, `publish`); what is missing is
     operator-declared routes that answer model queries under the same fixed-bytes
     sending rule.
   - **A device** — a browser or desktop surface. A device offers neither a
     file-system box nor a preimage to compare, so neither `exec_sound` (of a
     contained process) nor compare-and-swap applies to it; only the journal
     and the judge remain.
2. **More than a row (two laws change):**
   - **Another machine or another session** — a remote runner, cloud trigger, or
     a second principal's session. Across a machine boundary, the outcome of a
     request after a crash is frequently unknown, and what a verdict read cannot
     be compared atomically at start on the remote side — so soundness of the
     driver's journal at start becomes soundness within a lease, and a resumed
     run on another machine holds no file views from the first.

## Which driver each law is true of

Every soundness statement names its subject. Two host classes run Writfold:

| Host driver class | How it runs | What Core establishes | What Core does **not** establish |
|---|---|---|---|
| **Hook monitor (`hook-monitor`)** | Core invoked through another harness's hooks (for example Claude Code's `hooks.json`) | Soundness of Core's decision on each event **as reported** by that host, the session ledger of reported events, declared gate runs, and bound receipts | Soundness of what the host's tools actually wrote on disk, `nothing_beyond`, compare-and-swap on files/refs, or a performer's frame — that host's tools are opaque to Core, as an unboxed process is |
| **Kernel-linked driver (`kernel-linked`)** | Writfold's native harness (`writfold`), linking `writfold-core`'s kernels (`turn::step`, `authority`, `batch`, `change`) and owning the performers | Soundness of the driver's journal (`sound`), `nothing_beyond` under each performer's frame, compare-and-swap per store (with each store's documented crash/concurrency obligations), and bounded concurrency across independent agents | Unboxed shell commands (`outside: true`), hand edits outside Core's lock, and host-OS/Git/sandbox correctness (tested, not proved) |

`writfold kb guard selftest` probes a host's `hooks.json` registrations and
reports the host's driver class (`driver hook-monitor ok decides reported
events; tool IO is opaque to Core`) alongside every registered hook site and
rule check. See [assurance](assurance.md) for the per-law breakdown of what is
proved, model-checked, tested, and trusted.
