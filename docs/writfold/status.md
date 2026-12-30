# Implementation status

What this repository holds and how it is checked, as of the public/archive
split of 16 November 2026. The current authority is [mission.md](mission.md) and the current design is [design.md](design.md);
its [Component status](mission.md#component-status-15-november-2026) table is
the standing of each component. What you can run today, with the evidence
for each verb, is in the README's
[What works today](../guide/tour.md#what-works-today) table and in the
[guides](../guide/README.md).

## The binary

`writfold` has one command, `kb` (the knowledge-base verbs and the Claude
Code plugin hooks), plus `--version` and `--help`. `watch`, the read-only
terminal view, was removed on 18 December 2026 (#487): the harness is the
interactive surface. `writfold --version` prints `writfold <version>` only.

## The workspace

The [toolchain](../rfcs/2026-12-13-toolchain-monorepo.md) has a single
Cargo workspace. `apps/writfold` is the shipping application. `crates/` holds
libraries, `tools/` the xtask.
The [crawler](../rfcs/2026-12-26-crawl-border.md) (`apps/writfold-crawl`) is built and
released beside `writfold` as a small reference writer for flat lists of public pages (no credentials, no link following); the [store rehearsal](../guide/stores.md) uses a foreign second writer checked by `writfold kb snapshots check`.

| Crate | Role |
|---|---|
| `writfold` | the offline Core binary |
| `writfold-crawl` | released with `writfold` as a second static asset (`scripts/release build`); small reference [crawler](../rfcs/2026-12-26-crawl-border.md) for flat lists of public pages—no credentials, no link following (HTTP through `ureq`; local servers only in tests): seeds / `--seeds`, allowlist, robots.txt, size and time caps, redirects judged against the allowlist, `--world`, `--offline`, create-new store & confirmation writes, `writfold-crawl-report/2`, exits 0, 1, 2, 3 |
| `writfold-agent` | separate [native terminal](../../apps/writfold-agent/README.md) (development); the inline terminal owns the screen. `--demo` plays the harness scaffold with mocks |
| `writfold-harness` | harness engine scaffold ([machinery RFC](../rfcs/2026-12-18-harness-machinery.md)): events in, commands out, the proved turn step (`writfold_core::native::turn`, #464), mail, intake, mocks. No IO, no Core policy wired |
| `writfold-harness-view` | harness presentation model scaffold: scene, layout, live region, damage, frame clock. No terminal IO |
| `writfold-app` | the `kb` verbs' argument handling and output |
| `writfold-kb` | the KB: layout, index, reads, writes, runs, gates, plans, deliveries, guards and hooks |
| `writfold-core` | pure decision kernels; part of it is translated to Lean and proved ([aeneas.md](aeneas.md)) |
| `writfold-runtime` | native Git reads and the KB's Git calls, contained filesystem reads, owned subprocess groups |
| `writfold-sources` | citation, front matter and Markdown codecs, authored-material revision hash and the [read payload grammar](../rfcs/2026-11-25-agent-vocabulary.md#one-offline-read-contract-146) (syntax only) |
| `writfold-domain` | shared checked values (Git object IDs, digests, byte counts) |
| `writfold-xtask` | development-only source, dependency-graph and budget checks |

Models: `spec/KbWrite.tla` (KB writes and the transactional refresh),
`spec/KbRepair.tla` (publishing a rebuilt index by rename, and repair, from
v0.6.0-dev.14), `spec/KbRefresh.tla` (which files a refresh reads and what
it stores, from v0.6.0-dev.91.1), `spec/KbHookRead.tla` (what a guard's
hook decides from while others write, and its view of the index at its own
look) and `spec/RunGraph.tla` (the run
graph), each with mutants
and probes; see the
[assurance guide](../guide/assurance.md). [NativeRead](../../spec/NativeRead.tla)
models crash uncertainty and cancellation for one intended read. It is not
an implementation of the broker. The harness protocols are modelled before they
are wired (18 December 2026): `spec/HarnessSite.tla` (sites under late,
crashed and interrupted workers, #465), `spec/HarnessMail.tla` (subagents and
mail, #478), `spec/HarnessJournal.tla` (journal and resume, #470), `spec/HarnessAsk.tla` (the operator queue, #545),
`spec/HarnessSteer.tla` (messages typed during a turn, #872) and
`spec/HarnessEdit.tla` (the edit's publication, #455).

## Gates

`scripts/gate quality` (rustfmt, both clippy runs, the xtask checks and their
calibrations) and `scripts/gate unit` (the workspace tests) are required for
releases and optional for routine pushes to `main`;
[quality-gate.md](quality-gate.md) describes both. A push does not require a
local proofs run or a claims refresh. New or changed decisions still have to
pass the proofs gate before wiring. `scripts/release claims` runs the drift
check, `lake build`, the axiom audit and the mutants, and records
`proofs/claims.json`, which the quality gate refuses when it is older than
the kernel, proofs or `laws/core_mutants.py`. The Compose run
(`docker compose -f compose.proofs.yaml run --build --rm proofs`) is the
developer loop and records nothing.

## Archived

The edit trial flow and `serve`, `writfold tuft` and its adapter,
`writfold.agent/1`, Dolt publication and Omnigraph, with their crates, Lean
models, TLA+ models, qualification records, benchmark pilots, earlier
handovers and the earlier text of this page, moved to the private archive
`writfold-dev/writfold-archive`: under `public-split-2026-11-16/` with their
history, and as the last buildable public tree on the archive's branch
`public-main-pre-split` (tagged `pre-split-2026-11-16` in this repository).
The last release that includes them is `v0.5.0-dev.9`.

### Removed on 21 November 2026 (#54)

| Removed | Where it lives now |
|---|---|
| Tuft (the `tuft` crate; its resume cursor moved into `writfold-kb`, unchanged) | the archive's branch `public-pre-cleanup-2026-11-21` (commit `85611cf`, tag `pre-cleanup-2026-11-21`) |
| Splicery's `kb edit apply` / `edit recover` and the vendored kernel | Splicery: `writfold-dev/splicery`; the adapter: the same archive branch |
| Weft's assessed gate, the `assess` kernel and `proofs/Writfold/Assess.lean` | Weft: `writfold-dev/weft`; the gate, kernel and Lean: the same archive branch |
| The Verus formalization of `writfold-domain`, xtask's Verus audit and the proof-trust manifest | the same archive branch |
| The runtime's staged replacements, writer locks and synced writes | the same archive branch |

Edit and retrieval receipts already in a KB stay readable (`resume`, and as checklist evidence); nothing writes them now. The tools image still carries Verus until its next re-bootstrap.
