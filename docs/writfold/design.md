# Writfold design (current)

> **Status:** the one current design page, from 18 December 2026 ([#497](https://github.com/writfold-dev/writfold/issues/497)). An RFC that changes what is described here updates this page in the same change. It says what is, briefly, and links to the RFC for why. The numbered as-built record of every release before this date is frozen in [kb-v1-design.md](kb-v1-design.md); the standing direction is [mission.md](mission.md) and the rules are [AGENTS.md](../../AGENTS.md). Writfold has no users yet, so nothing here is kept for backward compatibility ([simplification RFC](../rfcs/2026-12-18-simplification.md)).

## Two halves

**Core** is the offline `writfold` binary (`apps/writfold`). Its one command is `kb`, plus the Claude Code plugin hooks (`kb hook`). Core answers why, status, tracker and impact questions about a project from Git text, each answer pinned to a source and marked when that source moved. Git text is the truth; a local SQLite index is derived and always rebuildable. No server, no companion process, no network, no viewer. `kb export` is the only view it offers: one JSON document ([export guide](../guide/export.md)).

**The harness** is the interactive surface: a separate application (`apps/writfold-agent`) on top of two scaffold crates. It may drive model providers and bounded agent tasks, and calls Core's libraries in process (its `kb` tool runs the verb line through `writfold-app`). It shares Core's rules and proofs, never a second planner, and keeps private session state outside the KB. Design: [native agent](../rfcs/2026-12-16-native-agent.md), [machinery](../rfcs/2026-12-18-harness-machinery.md), [final design](../rfcs/2026-12-18-harness-final-design.md).

## Crate map

Each Cargo member is classified in `tools/writfold-xtask/src/rings.rs` ([toolchain RFC](../rfcs/2026-12-13-toolchain-monorepo.md)): applications in `apps/`, libraries in `crates/`, tools in `tools/`.

| Member | Role |
|---|---|
| `apps/writfold` | the Core binary and its integration tests |
| `apps/writfold-agent` | the harness application (development) |
| `crates/writfold-app` | the `kb` verbs' argument handling and output, as a library |
| `crates/writfold-kb` | the KB: layout, index, reads, writes, runs, gates, plans, deliveries, guards, hooks |
| `crates/writfold-core` | pure decision kernels; part is extracted to Lean and proved |
| `crates/writfold-runtime` | native Git, contained filesystem reads, owned subprocess groups |
| `crates/writfold-sources` | citation, front matter and Markdown codecs, the read payload grammar |
| `crates/writfold-domain` | shared checked values (object IDs, digests, byte counts) |
| `crates/writfold-harness` | harness engine: events in, commands out, the proved turn step, mail, intake |
| `crates/writfold-harness-view` | harness presentation model: scene, layout, damage, frame clock |
| `tools/writfold-xtask` | source, dependency and budget checks (the quality gate) |

Size budgets: `writfold-app` modules at most 250 lines, functions at most 80. No `unwrap` or `expect`.

## The verb surface

`writfold kb help` lists the 35 verbs; [tour.md](../guide/tour.md#what-works-today) lists what is exercised.

| Group | Verbs |
|---|---|
| Sourced answers | `brief`, `context`, `why`, `status`, `find`, `impact`, `path`, `uses`, `timeline`, `delta`, `resume`, `runs` |
| Citations and the index | `stale`, `check`, `repos`, `index`, `lint`, `cite`, `checker`, `export` |
| Writing records | `init`, `checkpoint`, `record`, `observe`, `propose`, `proposals` |
| Policy and guards | `policy`, `guard`, `vocab` (and `kb hook`, which the plugin calls and `kb help` does not list) |
| Gates, plans, delivery | `gate`, `deliver`, `plan`, `handoff`, `catalog`, `agent` (`inspect`, `prepare`) |

Every verb says what it writes ([effects table](../guide/kb-layout.md#what-each-verb-writes)); a read verb leaves `HEAD` and `git status` unchanged. Output is rows with a trailer, or `--json`; exit codes are in [errors](../guide/errors.md) and [json](../guide/json.md).

## The record layout

A KB is a Git repository of text ([kb-layout](../guide/kb-layout.md)).

| Path | Holds |
|---|---|
| `inventory/assets`, `relationships`, `dossiers` | assets (kinds are your words), links and disputes, notes |
| `proposals/decision/<date>-<slug>/` | a decision: `proposal.md`, `gates.json` |
| `ktlo/`, `investigations/`, `signatures/`, `corrections/`, `runbooks/` | tickets, investigations, failure patterns, corrections, runbooks |
| `runs/<run-id>/` | one run: checkpoints, plan events and pins, gate receipts, statements, deliveries, invocations |
| `<project>/` | any other top-level directory |
| `.writfold/` | gates, guards, delivery modes, plans, vocabulary (kinds, relations, lifecycles), tools, skills, agent profiles, citation sources |

Records keep their schema names (`writfold-<name>/<n>`) and citation tokens (`⟦cite kind=… ⟧`); a new or changed one gets a `[[sort]]` row in `laws/laws.toml` ([entities](entities.md)). The index (`.git/writfold/kb-index-*.sqlite`) and run pointers are local and never tracked. A linked work tree without an index takes over a sibling work tree's by copy and refresh ([index files](../rfcs/2026-12-24-index-file-per-rebuild.md#taking-over-a-sibling-work-trees-index-1357)). A driven sitting of the harness keeps an append-only inbox beside its journal (`.git/writfold/journal/session-<id>.inbox.jsonl`, `writfold-inbox/1`) for `writfold-agent send`, `wait` and `stop`; every message ends in one of four journaled `fate` outcomes (`delivered`, `refused`, `bounced`, `lapsed`) ([sitting mail RFC](../rfcs/2026-12-23-sitting-mail.md)).

## Where decisions live

Every decision the product makes (met, stale, ready, skipped, complete, refused, allowed) lives in a pure kernel in `crates/writfold-core`, extracted with Charon and Aeneas and proved in Lean ([aeneas](aeneas.md)).

- **Laws** are plain Lean in `proofs/Calculus` with a doc comment each, listed in the generated [laws.md](laws.md); `laws/laws.toml` links each kernel to its law or declares it out with a reason.
- **Proofs** are in `proofs/` (`Writfold/` for the extracted code, `Audit.lean` for the axiom audit); `proofs/claims.toml` names what is claimed and `proofs/claims.json` records the last run.
- **Models** are TLA+ in `spec/`: the KB write and refresh (`KbWrite`, `KbRepair`), the run graph (`RunGraph`), invocation and the harness protocols.
- **Tested only**: parsers, file and Git IO, rendering, numeric plumbing. Each RFC says which parts are which.
- New or changed decision logic comes with an RFC that lists its theorems first, and is proved before a verb is wired to it. A removed kernel goes with its law rows, mutants and claims rows in one commit. An old receipt is never relabelled.

## Gates and releases

`scripts/gate quality` (rustfmt, clippy, xtask checks, tauten, generated pages) and `scripts/gate unit` (workspace tests) are voluntary on routine pushes and required for a release ([quality-gate](quality-gate.md)). `scripts/release claims` runs the proofs gate (drift check, `lake build`, axiom audit, mutants) and records `proofs/claims.json`; `scripts/release cut VERSION` runs preflight, claims, unit and quality. Gate receipts are KB records ([gates guide](../guide/gates.md)), so a gate's standing is recomputed on every read and never stored.

## Where to read next

| Question | Page |
|---|---|
| What is the direction and scope? | [mission.md](mission.md) |
| What is built next, and in which order? | [release-plan.md](release-plan.md) |
| What must I follow when changing the code? | [AGENTS.md](../../AGENTS.md), [CONTRIBUTING.md](../../CONTRIBUTING.md) |
| Why was something designed this way? | the RFC, found through [the registry](../rfcs/README.md#registry) |
| What can I run? | [tour.md](../guide/tour.md), the [guides](../guide/README.md) |
| What was built, release by release, before 18 December 2026? | [kb-v1-design.md](kb-v1-design.md), [changes.md](../guide/changes.md) (frozen) |
| What is proved? | [laws.md](laws.md), [assurance](../guide/assurance.md) |
