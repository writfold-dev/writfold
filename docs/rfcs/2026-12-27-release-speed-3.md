---
rfc: "2026-12-27-release-speed-3"
title: "Release speed 3: cut non-kernel release time from ~80 minutes to ~10–15 minutes without weakening assurance"
status: accepted
implementation: in-progress
authors:
  - tknawara
created: 2026-12-27
updated: 2026-12-27
issue: "https://github.com/writfold-dev/writfold/issues/1890"
milestone: "Release speed"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Release speed 3

Accepted on 27 December 2026 by the owner (single monorepo preserved; all
formal proofs, static musl binaries, and test coverage preserved; no
weakening of release gates).

## Summary

Cutting a tiny, zero-kernel bugfix release (`v0.6.0-dev.91.7.5`) took **~80–90
minutes** and OOM-killed inside the 12 GiB `quality` container. Measuring
every step from actual cut logs (`v0.6.0-dev.91.7.5`, `v0.6.0-dev.91.7.6`)
and KB gate receipts (`quality-20261227T173331Z-ae7cb2`) exposed six concrete
bottlenecks, none of which added assurance:

1. Whole-workspace `cargo tauten check` ran **four times** in one cut
   (`preflight` 17m, standalone `cut` step 13m, `quality` `tauten-check`
   15m, `quality` `committed-passes` calibration 15m → 12 GiB OOM).
2. Even after cutting it to one run inside `quality`, single-core `cargo
   tauten check` (#1199) accounted for **1,002.7s / 1,119.9s (89.5%)** of
   the entire `quality` gate; all 150 other checks combined took **1m 57s**.
3. `full_owed` forced a 6-hour `--full` mutant calibration after 10 ship
   cuts even when **zero bytes** changed in `crates/writfold-core/`,
   `proofs/`, or `laws/core_mutants.py` since the last full record.
4. `instance-replay` (2m 21s – 5m 28s) ran serially *after* `unit` even
   though it depends only on the `build` binary.
5. `compose.yaml` capped `cpus: 8`, `CARGO_BUILD_JOBS: 8`, and
   `WRITFOLD_TEST_JOBS: 4` on a 32-core workstation, and `Cargo.toml`
   serialized release LLVM codegen with `codegen-units = 1` alongside
   `lto = "thin"`.
6. `proofs/claims.json` is **32 MB** in Git (673 claims × ~50 KB repeated
   `inputs`/`check_inputs` maps), and `proofs/Dockerfile` rebuilds `.lake`
   from cold (~6 min) on every `claims` run.

## Baseline measurements (27 December 2026)

| Step | `91.7.5` before | `91.7.5` after 1st fix | `91.7.6` (with preflight fix) |
|---|---:|---:|---:|
| `preflight` | 15m 52s | 16m 59s | **0m 15s** |
| `build` (musl release) | 3m 26s | 3m 37s | 3m 37s |
| `claims` (0 mutants) | 7m 20s | skipped | 10m 39s (cold `lake build` 6m 07s) |
| `unit` (438 groups) | 5m 58s | 6m 00s | 9m 04s (contending with `claims`) |
| `replay` (1,500 KBs) | 4m 27s | 2m 21s | 5m 28s (serial after `unit`) |
| `timing` | 0m 28s | 0m 24s | 0m 30s |
| standalone `tauten-check` | 13m 11s | removed | removed |
| `quality` | 42m 36s (OOM) | **18m 40s** (158/158) | (89.5% = single-core tauten) |
| `publish` + `push` + `site` + `close` | — | 1m 23s | — |

## Proof obligations

None. Nothing in `crates/writfold-core/`, `proofs/`, or `laws/core_mutants.py`
is modified by this RFC's immediate implementation (preserving all 673
recorded claims and 0 stale mutants). Changes under `proofs/` (`.lake` cache
persistence) are explicitly deferred to the next proof release (`dev.91.8`)
so they never trigger an unplanned mutant recalibration.

## Decisions

### Landed in `v0.6.0-dev.91.7.5` and `v0.6.0-dev.91.7.6`
1. **Scope `tauten-calibration-committed-passes` to `--package writfold`**
   (`5f14dd5e7`): exact positive control for the crates mutated by the
   negative calibrations (`writfold`, `writfold-sources`), eliminating the
   12 GiB OOM and saving ~15 min per `quality` run while `tauten-check`
   still checks the full workspace.
2. **Drop duplicate standalone `tauten-check` in `release_cut.py`**
   (`5f14dd5e7`): `quality` runs `tauten-check` immediately after on the
   exact same commit (~13 min saved).
3. **Defer whole-workspace `tauten-check` in `cut` `preflight` to `quality`
   when `claims` is fresh** (`8bc890d81`): non-kernel `preflight` drops from
   17 min → **15 s**. Kernel/proof cuts and `--full` cuts still run it up
   front to fail fast before long proof runs.
4. **Cache passed `preflight` per commit SHA in `steps.json`** (`8bc890d81`):
   resuming a cut on the same clean commit skips `preflight`.
5. **Do not force `--full` after 10 ship cuts when kernel and proofs are
   byte-identical to the last full record** (`b0cbbaa09`): stable tags
   (`v0.6.0`) and kernel-changing sequences still require `--full`.

### Implemented in this slice (`#1890`)
6. **Run `replay` in parallel with `unit`** once `build` finishes (nested
   `Lanes` inside `release_cut.py`): `replay` only consumes the musl binary
   from `build`, taking 2.4–5.5 min directly off the critical path.
7. **Drop duplicate `rustfmt` step in `release_cut.py`**: `cargo fmt --all
   --check` already runs in both `preflight` and `quality`.
8. **Parallelize whole-workspace `tauten-check` by `--package` +
   `--structure-only`** in `scripts/tauten_step.py`:
   - In `cargo-tauten 0.9.1`, all four `scope = "workspace"` rules
     (`TAU-H001`, `TAU-T001`, `TAU-T002`, `TAU-P005`) are structural and
     run in ~1–2 s via `cargo tauten check --structure-only --format json`.
   - All crate-scope rules (including `TAU-R001` baseline entries for that
     crate) produce identical findings under `--package <member>` (proved
     by tauten's `tests/package.rs::one_crate_gives_its_whole_workspace_findings`).
   - Running `--structure-only` plus all workspace members via `--package`
     in parallel (`max_workers = 3`, largest crates first, inside the 12 GiB
     container) preserves 100% of findings while cutting `tauten-check`
     wall-clock by ~3× without changing `cargo-tauten` or the 12 GiB limit.
9. **Raise Compose defaults for the 32-core host** (`compose.yaml`):
   `WRITFOLD_BUILD_CPUS:-16`, `WRITFOLD_BUILD_JOBS:-16`,
   `WRITFOLD_TEST_JOBS:-12` (all remain overridable by environment variable).
10. **Set `codegen-units = 16` with `lto = "thin"`** in `[profile.release]`
    (`Cargo.toml`): keeps ThinLTO cross-unit optimization, `strip = "symbols"`,
    `panic = "abort"`, and `overflow-checks = true` (TAU-H001), while
    unblocking parallel LLVM codegen across crates (~1.5–2 min saved on
    `build`; runtime latency remains gated by `timing`).

### Tracked follow-ups (separate changes)
- **Persist `.lake/build` cache** across `claims` runs (landed in the
  `v0.6.0-dev.91.8` proof cut so `proofs/` edits ride a planned proof run).
- **Upstream `tauten` fixes** (`~/workspace/tauten`): memoize effects-pass
  type expansion (#1199: 15m → <1m) and deduplicate shared `inputs` /
  `check_inputs` maps in `claims.json` (32 MB → ~200 KB).
- **`cargo-nextest` + `mold`** in `docker/Dockerfile.tools` (next tools
  image re-bootstrap) to eliminate per-binary test tails (`kb_plan_revise`
  147s → ~45s total `unit` exec).

## Decision log

- 2026-12-27: drafted and accepted under the owner's direction to remove
  release friction before continuing the `v0.6.0` release train, preserving
  the monorepo, static musl binaries, full test coverage, and Lean proofs.
