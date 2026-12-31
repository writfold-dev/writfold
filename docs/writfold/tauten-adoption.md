# tauten adoption

## Current state (tauten 2.11 / v2.11.1, 31 December 2026)

Upgraded to **tauten 2.11 (`v2.11.1`, commit `1552c0a0`)** ([#1928](https://github.com/writfold-dev/writfold/issues/1928), advancing [#1920](https://github.com/writfold-dev/writfold/issues/1920)), pinning `tauten`, `ghcr.io/tauten-dev/tauten-cli:v2.11.1`, and `ghcr.io/tauten-dev/tauten-lean:v2.11.1` across Cargo, Docker, proofs, scripts, and admitted `writfold-tools@sha256:d9a2e8e519eb`:

- **Minimal pure-crate runtime closure (`default-features = false`):** Workspace `tauten` dependency now sets `default-features = false` (tauten#265), keeping `getrandom` and `rustix` completely out of pure deterministic crates (`writfold-domain`, `writfold-sources`, `writfold-records`, `writfold-harness`) while letting IO crates opt into `entropy`, `identity`, or Unix `dir-fd` (`ReadDirFd`/`WriteDirFd` + symlink-following/`resolve`/`create_dir_all`) explicitly as needed.
- **Lean-proved transitive dependency deny & manifest `allowed_deps` (`TAU-M005`, `TAU-M002`):** Enabled `[dependencies_policy] deny = ["openssl", "openssl-sys"]` in `tauten.v2.toml` to enforce rustls-only builds transitively via the Lean-proved `ext_dep_check` kernel, alongside manifest `allowed_deps` checking (`TAU-M002`), `<impl T>` MIR normalization, held-fd `*at` / `AT_FDCWD` detection, and zero ratchet regressions (`0 error(s)` across 17 crates, `kernel budget_clean=true`).
- **Compiled Rust Aeneas splitter & offline extraction (`cargo-tauten split-lean`, `v2.11.1`):** Upgraded `compose.proofs.yaml`, `proofs/gate.sh`, `proofs/cells/gate.sh`, `proofs/owner/gate.sh`, `proofs/refresh.sh`, and `scripts/` to `tauten-lean:v2.11.1` (defaulting `CARGO_NET_OFFLINE=true` in `proofs extract`), refreshed `cells-proofs.json`, `owner-proofs.json`, `THIRD-PARTY-NOTICES`, and `bounded.json`, and verified `cargo-tauten proofs` and `scripts/tauten-check`.

### Prior state (tauten 2.4 / v2.4.0, 30 December 2026)

Upgraded to **tauten 2.4 (`v2.4.0`, commit `7c49364`)** ([#1926](https://github.com/writfold-dev/writfold/issues/1926), advancing [#1920](https://github.com/writfold-dev/writfold/issues/1920)), pinning `tauten`, `ghcr.io/tauten-dev/tauten-cli:v2.4.0`, and `ghcr.io/tauten-dev/tauten-lean:v2.4.0` across Cargo, Docker, proofs, scripts, and admitted `writfold-tools@sha256:4a137ee5f2fc`:

- **Locked `writfold-harness` pure (`effects = []`):** Dropped the `effects = ["net"]` workaround on `writfold_harness_flow` and `writfold_harness_engine` now that v2.2+ resolves pure `core::net::IpAddr` parsing without false network effects. **10 crates/components** are now locked to `effects = []` (`writfold-core`, `writfold-cells`, `writfold-domain`, `writfold-syntax`, `writfold-sources`, `writfold-records`, `writfold-harness-model`, `writfold-harness-flow`, `writfold-harness-engine`, `writfold-harness-view`).
- **Boundary-complete persisted schema enforcement (`TAU-P002`):** Enabled `[persisted] require_boundary_annotations = true` in `tauten.v2.toml`. Annotated 6 on-disk schema roots with `#[tauten::persisted]` (`writfold_sources::snapshot::{Snapshot, StrictSnapshot}`, `writfold_sources::snapshot::report::Report`, `writfold_sources::snapshot::check::CheckReport`, `writfold_agent::record::Entry`, `writfold_crawl::world::Raw`), growing `tauten-persisted.lock` from 7 roots (33 local ADTs) to **13 roots (50 local ADTs)**, and audited 6 ephemeral non-persisted DTOs in `[persisted].exempt_types` (`writfold_app::kb::export::Listed`, `writfold_sources::material::Projection`, `writfold_sources::read_contract::{Arguments, Slice, ErrorBody}`, `writfold_sources::read_contract::project::Frame`).
- **Agent trigger table & zero ratchet growth:** Added the 1-page `Tauten 2.4 Agent Trigger Table` (`cargo tauten init --agent-guide`) into `AGENTS.md`. `cargo-tauten check` passes with `0 error(s)` across 17 crates (`kernel budget_clean=true`), with zero regressions in `tauten-modules-ratchet.toml` or `tauten-structure-ratchet.toml`.
- **Lean 4.35 proofs & `emit-lean` contract predicates:** Refreshed `proofs/Domain/WritfoldDomain.lean` under `tauten-lean:v2.4.0` (`types=23`, `pure_fns=33`, `contract_preds=1` emitting `ids_lower_hex_requires`), verified zero drift and `lake build Calculus Extracted Writfold Audit` (`10,374` theorems, `3,940` required claims), and refreshed `cells-proofs.json`, `owner-proofs.json`, `THIRD-PARTY-NOTICES`, and `bounded.json`.

### Prior state (tauten 2.1 / v2.1.0, 29 December 2026)

Upgraded to **tauten 2.1 (`v2.1.0`, commit `326de23`)** ([#1905](https://github.com/writfold-dev/writfold/issues/1905)), landing preserved marker proc-macros ([tauten#236](https://github.com/tauten-dev/tauten/issues/236)/[#237](https://github.com/tauten-dev/tauten/issues/237)), compiler-native structural health budgets ([tauten#240](https://github.com/tauten-dev/tauten/issues/240)), selective `allowed_deps` ([tauten#239](https://github.com/tauten-dev/tauten/issues/239)), and parallel/cached proof gates ([tauten#238](https://github.com/tauten-dev/tauten/issues/238)):

- **Removed TOML marker mirrors (`tauten#236`/`#237`):** Deleted the workaround `must_finish`, `[startup] entry`, and `[persisted] types` lists from `tauten.v2.toml`. `tauten-driver` now reads `#[tauten::must_finish]`, `#[tauten::startup]`, `#[tauten::persisted]`, and `#[tauten::pure]` directly from source; `tauten-persisted.lock` now covers 7 root ADTs (33 local ADTs), automatically picking up `DeclFile` and `RecordedDecls` in `writfold-kb::gate::declarations`.
- **Direct `#[tauten::pure]` enforcement & deeper v2.1 primitives:** Annotated pure domain/record/URL functions and impls with `#[tauten::pure]` and `#[tauten::requires]`; added `Sha256Hex` (`#[tauten::refined(value.len() == 64, serde)]`) in `writfold-records`; migrated `writfold-harness::drive::flights::Flights` from `BTreeMap<u64, Out>` to Lean-proved generational `tauten::pool::Pool<Out>` (`tauten-pool-kernel` A06); added world-logged `tauten::machine::Machine` + `#[derive(tauten::Conform)]` conformance tests over `writfold_harness_view::owner` (`apps/writfold-agent/tests/owner_conform.rs`).
- **Compiler-native `[structure]` budgets & shrink-only ratchet (`tauten#240`):** Enabled `[structure]` in `tauten.v2.toml` (`max_cognitive_complexity = 25`, `max_nesting_depth = 5`, `max_file_prod_sloc = 420`, `max_struct_fields = 20`, `max_enum_variants = 25`, `max_inherent_methods = 30`, `deny_panics = true`, `allow_expect = false`) with `tauten-structure-ratchet.toml` (`cog=20, nesting=0, files=0, adts=26, panics=0`). `cargo-tauten check` passes with `0 error(s)` across 17 crates.
- **Parallel extraction & `TAUTEN_LAKE_CACHE` (`tauten#238`):** Updated `compose.proofs.yaml`, `proofs/gate.sh`, `proofs/cells/gate.sh`, `proofs/owner/gate.sh`, `proofs/refresh.sh`, `docker/Dockerfile.tools`, and `toolchains.lock.json` to `v2.1.0`; `proofs/gate.sh` runs `emit-lean` (`writfold-domain`) and Charon+Aeneas extraction (`writfold-core`) in parallel and honors `TAUTEN_LAKE_CACHE`.

### Prior state (tauten 2.0 / v2.0.3, 28 December 2026)

Upgraded to **tauten 2.0 (`v2.0.3`, commit `ce37cf8`)** ([#1899](https://github.com/writfold-dev/writfold/issues/1899)), landing fixes for all six upstream issues Writfold filed ([tauten#226](https://github.com/tauten-dev/tauten/issues/226)–[#231](https://github.com/tauten-dev/tauten/issues/231)) plus `#232`–`#235`:

- **Tightened pure & network-free effect budgets (`tauten.v2.toml`):** With `tauten#226` (`dyn::Fn/FnMut` scoping) and `#234` fixed, **7 crates/components are now locked to `effects = []`** (`writfold-core`, `writfold-domain`, `writfold-syntax`, `writfold-sources`, `writfold-records`, `writfold-harness-view`, `writfold-harness-model`), and Core (`writfold`, `writfold-app`, `writfold-kb`, `writfold-index`, `writfold-runtime`) is locked network-free (`net` removed). Removed the 2 stale cross-crate collision rows from `tauten-modules-ratchet.toml` (`tauten#231`). `scripts/tauten-check` passes with `0 error(s)` across 16 crates (`1.39s` warm).
- **Deleted local `Calibrate.lean` fork (`tauten#227`):** `proofs/Calibrate.lean` now calls upstream `Tauten.Calibrate.runCalibrationChunks` directly from pre-packaged `/opt/tauten-machine` inside `ghcr.io/tauten-dev/tauten-lean:v2.0.3` (no git clone on build). Verified `cargo-tauten proofs` PASS (`673/673` claims, `1,352` perturbations, `failures=0` across 4 parallel shards in `327.8s`).
- **Tools image & 0.x leftovers:** `docker/Dockerfile.tools` copies `v2.0.3` from `ghcr.io/tauten-dev/tauten-cli:v2.0.3` (`cargo-tauten --version` → `cargo-tauten 2.0.3`, `tauten#229`), admitted in `toolchains.lock.json` and `qualification/toolchain-observation.json`. Cleaned remaining 0.x references in `scripts/bounded_run.py`, `CONTRIBUTING.md`, `laws/glossary.toml`, and `proofs/Audit.lean`.
- **Runtime library & Sovel macros (`tauten` `v2.0.3`):**
  - `tauten::cap` + `#[tauten::startup]` (`TAU-S050` enabled in `tauten.v2.toml`): `writfold-fetch` accepts origin-pinned `HttpEndpoint` capabilities with `RedirectPolicy::SameOriginMaxHops(5)` (minted only at startup boundaries in `writfold-crawl` and `writfold-agent`); `writfold-crawl` also mints `WallClock` and `WriteDir`, and `writfold` checks `Subprocess::allow` at startup.
  - `#[tauten::refined]` (`Sovel A82`): `OneBasedLine` in `writfold-domain` (auto-emitted to `proofs/Domain/WritfoldDomain.lean` by `emit-lean`) and Serde-checked `RecordId`, `LineNumber`, `ShortHex` in `writfold-records`.
  - `tauten::stamped::{Rev, StateCell, Stamped}` + `#[derive(tauten::Marked)]`: in-flight model requests in `writfold-harness::drive::flights` stamp each flight before leaving the session thread and reject stale arrivals via `StateCell::commit` if the turn was withdrawn.
  - `#[tauten::must_finish]` (`TAU-R006`): `writfold_index::atomic::StagedFile` enforces linear completion (`publish_create` / `publish_replace`) on all normal and `?` paths.
  - `#[tauten::persisted]` (`TAU-P001`): annotated directly on all 5 persisted root ADTs (`Record`, `Facts`, `Cursor`, `Receipt`, `Filed`); static `#[tauten::ensures]` on pure invariants (`writfold_domain::plan_view::Plan::place`, `writfold_records::hex::hex`, `writfold_fetch::url::origin`); `tauten::durable::SharedManualClock` in deterministic TTL tests.
  - Filed upstream [tauten-dev/tauten#237](https://github.com/tauten-dev/tauten/issues/237) (identity proc-macro marker attributes stripped before `after_analysis` HIR extraction; mirrored in `tauten.v2.toml` `[startup]`/`[protocol]`/`[persisted]` so enforcement is active today).

### Prior state (tauten 2.0 / v2.0.2, 28 December 2026)

Completed the full clean-slate migration to **tauten 2.0 (`v2.0.2`, commit `861dd89`)** ([#1898](https://github.com/writfold-dev/writfold/issues/1898)):

- **Declarative config (`tauten.v2.toml`):** Replaced all 0.x `[workspace.metadata.tauten]` / `[package.metadata.tauten]` entries across 15 manifests, `tauten-baseline.json`, and `AGENTS.tauten.md` with [`tauten.v2.toml`](../../tauten.v2.toml), [`tauten-modules-ratchet.toml`](../../tauten-modules-ratchet.toml), and [`tauten-persisted.lock`](../../tauten-persisted.lock).
  - Pure crates locked to `effects = []`: `writfold-core`, `writfold-domain`, `writfold-syntax` (`writfold-records`, `writfold-sources`, `writfold-harness`, and `writfold-harness-view` wait on [tauten-dev/tauten#226](https://github.com/tauten-dev/tauten/issues/226) for global `dyn::std::ops::Fn/FnMut` scoping).
  - Intra-crate components with `require_component_coverage = true` quarantine the `writfold-kb` (6 layers) and `writfold-harness` (3 layers) module cycles in shrink-only `tauten-modules-ratchet.toml`.
  - Transitive persisted schema lock (`TAU-P001`): 5 on-disk roots (`Record`, `Facts`, `Cursor`, `Receipt`, `Filed`) covering 26 local ADTs in `tauten-persisted.lock`.
- **Zero `TAU-A020` waivers (`deny_join_handle_drop = true`):** Audited and fixed all 50 detached `JoinHandle` drops across `writfold-runtime`, `writfold-kb`, and `writfold-agent` — fixing early-return `?` handle drops (`gh.rs`, `selftest/run.rs`, `live.rs`, `commit/git.rs`, `ignored.rs`, `live/tree.rs`), adding RAII `JoinGuard` for channel/pipe-stopped workers (`colours.rs`, `held.rs`, `plan/watch.rs`), and routing deadline-bounded / OS-blocked threads through `writfold_runtime::threads` supervision that reaps finished handles via `.join()`.
- **Compiler-backed MIR/HIR checks (`~22s` cold / `10.5s` incremental vs `11m42s` in 0.12.0):** `docker/Dockerfile.tools` copies `cargo-tauten`, `tauten-driver`, `tauten-v2`, and the pinned `nightly-2026-09-17` sysroot from `ghcr.io/tauten-dev/tauten-cli:v2.0.2`. `scripts/tauten-check` and `scripts/tauten_step.py` run offline inside `writfold-tools` with 4 calibrations (`committed-passes`, `pure-effect-named` → `TAU-E001`, `join-handle-drop-named` → `TAU-A020`, `persisted-drift-named` → `TAU-P001`).
- **Shared Lean image, `emit-lean`, and Lean-native calibration (`cargo-tauten proofs`, `218s` across 4 parallel shards):**
  - Replaced bespoke `proofs/Dockerfile` with `ghcr.io/tauten-dev/tauten-lean:v2.0.2` in `compose.proofs.yaml` (closing [#176](https://github.com/writfold-dev/writfold/issues/176) and the toolchain-image debt of [#490](https://github.com/writfold-dev/writfold/issues/490)).
  - Wired `cargo-tauten emit-lean -p writfold-domain` into `proofs/Domain/WritfoldDomain.lean` (`0.17–0.32s` emit + `0.83s` bare Lean 4.35 typecheck) with drift checking in `proofs/gate.sh`.
  - Replaced `proofs/mutants.py`, `proofs/calibrate.py`, `proofs/tauten_gate.py`, `proofs/tauten-gate.sh`, `proofs/claims.toml`, `proofs/claims.json`, `proofs/lean_build.py`, `proofs/total_check.py`, `scripts/claims_mutants.py`, `scripts/mutant_cones.py`, `scripts/ship_control.py`, and `scripts/lean_bindings.py` with Lean-native `proofs/Calibrate.lean` (built on `TautenMachine.Calibrate` at `v2.0.2` with 4-way `TAUTEN_CALIBRATE_SHARD=k/4` sharding in `proofs/gate.sh`) driven by `cargo-tauten proofs`.
- **Upstream feedback filed on `tauten-dev/tauten`:** [#226](https://github.com/tauten-dev/tauten/issues/226) (`dyn::Fn/FnMut` workspace tainting), [#227](https://github.com/tauten-dev/tauten/issues/227) (eta-reduced `mapReturnBody`, `env.isProjectionFn` in `claimExtractedCluster`, `allowOpaque := true` in `directDeps`), [#228](https://github.com/tauten-dev/tauten/issues/228) (`emit-lean` warm target-dir no-op), [#229](https://github.com/tauten-dev/tauten/issues/229) (`--version` and `<subcmd> --help`), [#230](https://github.com/tauten-dev/tauten/issues/230) (`TAU-A020` `MutexGuard`/`Result Err(_)` false positives), [#231](https://github.com/tauten-dev/tauten/issues/231) (unqualified local ADT `def_path` cross-crate collisions).

### Prior state (cargo-tauten 0.12.0, 28 December 2026)

Moved the pin from `cargo-tauten 0.9.1` to `0.12.0` (`v0.12.0`, `c2c08a8`, following `tauten/docs/MIGRATING-0.12.md`, Refs [#1890](https://github.com/writfold-dev/writfold/issues/1890)):

- **Pinned CLI & tools image:** `docker/Dockerfile.tools` installs `cargo-tauten 0.12.0` (`--locked --git https://github.com/tauten-dev/tauten --tag v0.12.0`), admitted as `writfold-tools@sha256:876bb0e3fe4b72e328cc2ff6128aadfe57175dba80866b3f31b7f48f7ba64172` in `toolchains.lock.json` and `qualification/toolchain-observation.json`. `AGENTS.tauten.md` refreshed via `cargo tauten init --refresh-profile`.
- **Lint scoping & calibrations:** `TAU-N001`, `TAU-N002`, and `TAU-P003` are now `kernel`-tier only (`TAU-H001` remains workspace-wide); `TAU-F001` is deprecated. `tauten-baseline.json` already has `0` entries. `scripts/tauten_step.py`'s `core`-tier negative calibration is now `ambient-io-named` (planted `std::fs::read` in `writfold-sources` → `TAU-A001`, verified in `13.7s`).
- **In-Lean proof calibration & `TautenMachine`:** `proofs/lakefile.toml` and `proofs/lake-manifest.json` require `TautenMachine` at `v0.12.0` (`subDir = "lean/tauten-machine"`, prebuilt in `proofs/Dockerfile`'s `deps` stage). `proofs/gate.sh`, `proofs/tauten-gate.sh`, `proofs/tauten_gate.py`, and `proofs/calibrate.py` default to `TAUTEN_CALIBRATE=lean` (with `TAUTEN_CALIBRATE=rust` preserving legacy Rust-source replay) and emit per-theorem axiom closures.
- **Measured `0.12.0` timings on Writfold (`673` claims, `1,253` mutants, `7,397` theorems):**
  - `lake build`: `203–215s`; `calibrate.py --self-test` (4 vacuous/unanchored cases): all 4 rejected (`185s`, ~`46s` each).
  - Full 673-claim / 1,253-mutant single-session calibration (`calSpecs` chunked in 40-item lists to avoid Lean's `maxRecDepth` 512 limit): **`402s` (6m42s)** on 1 thread (~30×–45× faster than sequential Rust replay). `673/673` had all extracted-code theorems killed; `645/673` passed end-to-end (`28` pure-model companion theorems over `Calculus.*` enums / `Option` / `List` wait on a multi-`proofLibs` + `Option`/`List` calibration follow-up or `tauten 2.0` cutover before refreshing `proofs/claims.json` under `TAUTEN_CALIBRATE=lean`).

### Prior state (cargo-tauten 0.9.1, 13 December 2026)

The [toolchain rings](../rfcs/2026-12-13-toolchain-monorepo.md) are also
Tauten layers (#415). `[workspace.metadata.tauten]` orders `kernel`, `domain`,
`adapter`, `composition`, `presentation`, `application`, `tool`. Each member
names a `layer` as well as a trust `tier`. TAU-T004 checks normal imports;
`tools/writfold-xtask` checks the declared order, ownership, exact edges
(including dev and build dependencies) and the KB dependency closure. The
`outward-layer-named` calibration moves only the CLI layer inward and demands
TAU-T004. No new exceptions or baseline slots.

tauten is a strictness profile for agent-written Rust: each crate declares a
tier, and `cargo tauten check` applies that tier's rules (clippy lints plus
tauten's structural checks). The end state and its steps are in the
[adoption RFC](../rfcs/2026-11-27-tauten-adoption.md), tracked in
[#171](https://github.com/writfold-dev/writfold/issues/171).

- **Pinned version:** `cargo-tauten` 0.9.1 from crates.io, installed in the
  tools image (`docker/Dockerfile.tools`) and named in `toolchains.lock.json`
  ([#100](https://github.com/writfold-dev/writfold/issues/100); moved from
  0.6.0 in [#400](https://github.com/writfold-dev/writfold/issues/400), see
  [Moving the pin to 0.9.1](#moving-the-pin-to-091-5-december-2026)). The lint and
  the claims use it. `scripts/tauten-check` and `scripts/release claims`
  compare `cargo tauten --version` with the lock and exit 2 on a mismatch;
  `scripts/tauten-check --any-version` is for trying another version and no
  gate passes it ([#174](https://github.com/writfold-dev/writfold/issues/174)).
  The committed record was made by 0.6.0: 0.9.1 binds fewer `lean:` inputs
  (tauten#124) and finds it stale for 358 of 390 claims until the next
  `scripts/release claims` records the new keys (594 of 639 mutants re-run).
- **What the quality gate requires** ([#173](https://github.com/writfold-dev/writfold/issues/173)):
  its `tauten-check` step (`scripts/tauten_step.py`) runs `cargo tauten check`
  offline and passes when no error-level finding lies outside
  `tauten-baseline.json` and no baseline slot is stale (TAU-R001). Before
  that it compares the commit `proofs/claims.json` was recorded at with the
  tree; a change under `crates/writfold-core` or `proofs/`, or to
  `laws/core_mutants.py` (#361), since then fails
  by name: "proofs/claims.json was recorded at <commit>; … Run scripts/release
  claims and commit the record." Three calibrations run on copies: a planted
  unchecked `+` in `writfold-sources` (named TAU-N001), a comment edit in the
  kernel (the stale-record message), the tree as committed (passes). The
  receipt names the step and the tool version. No gate step writes the
  baseline or the record.
- **After a kernel or proofs change:** prove new or changed decisions and
  pass the proofs gate before wiring. The developer loop is
  `docker compose -f compose.proofs.yaml run --build --rm proofs` or
  `cargo tauten proofs try`; neither records. Routine pushes to `main` do
  not require a local run or a fresh record. For quality, run
  `scripts/release claims` on the committed change and commit the refreshed
  `proofs/claims.json` before `scripts/gate quality`. The claims step refuses
  a recorded claim that would lose a theorem or mutant without an `[[amend]]`,
  and an `[[amend]]` that excuses nothing against the committed record
  ([#99](https://github.com/writfold-dev/writfold/issues/99)): retire it in
  the claims commit after the one it excused.
- **The baseline:** 217 accepted findings, by crate `writfold-core` 95
  (outside the extraction roots, and `plan::splice`), `writfold-sources` 92
  (parsers), `writfold-runtime` 19, `writfold-kb` 11. It only shrinks
  (`cargo tauten baseline`, never `--allow-increase`).
- **Still a pilot:** warnings (no rule promoted), the tier of `writfold-kb`,
  tauten's shared proof runner ([#176](https://github.com/writfold-dev/writfold/issues/176)),
  the baseline burn-down ([#103](https://github.com/writfold-dev/writfold/issues/103),
  [#177](https://github.com/writfold-dev/writfold/issues/177)).
- **What a ship-level claims run binds** (#361, #365,
  [RFC](../rfcs/2026-12-24-ship-level-mutants.md)): each kernel mutant's
  result to its claim's translation (the declarations its function reaches)
  and proof files with what they import, to its `Mutant(...)` entry and the
  rest of `proofs/mutants.py`, to every non-Lean file left under `proofs/`,
  and to the tool identities the gate prints (the proofs image's `deps` stage
  ID, Lean, Charon, Aeneas). Not to the import cone of the translation files
  it changed: every mutant is declared without `direct` in the generated part
  of `proofs/claims.toml` (`scripts/claims_mutants.py`). The laws registry and
  the calculus's core mutants live in `laws/`, outside every claim's inputs;
  core mutants run in their own gate stage, before the kernel mutants, each bound to its entry and its
  import cone over the calculus (#390): a ship run calibrates those whose
  entry or cone changed since the record's commit (all of them when a file
  every one reads changed), a full run all of them. `scripts/release claims`
  prints, before the gate starts, each changed Lean file with the number of
  mutants whose cone holds it and the imports or theorem files that brought it
  there (#389).
- **What a record says about a mutant** (#365). Every run proves the whole
  Lean build, the axiom audit and the drift check, and runs each new or
  changed mutant, which must break exactly the theorems it names. A result
  marked `observed` was checked that way by this run. A result marked
  `carried` was not run: it was observed at the commit `observed_at` names,
  and nothing its kill depends on has changed since. That a carried mutant
  still breaks *no other* theorem has not been checked since that commit: a
  proof file outside its claim may have come to depend on what it changes.
  The full set, which checks that again for every mutant, runs for every
  stable tag, for the last release of a milestone, and at least every
  10 releases (`scripts/release cut`); one that does not pass leaves
  only a full release possible.
- **Agent profile:** [`AGENTS.tauten.md`](../../AGENTS.tauten.md) is the
  profile 0.9.1 writes (`cargo tauten init --write` in an empty workspace),
  copied in unchanged. Two points where `AGENTS.md` wins, which the profile does not
  know: kernel arithmetic and indexing in extracted code are left to the
  proofs, and the profile's "Proved kernel code" notes name tauten's
  template toolchain (`lean-4.35.0-aeneas-c5eb4a2-charon-8cae8fd`) where
  Writfold pins its own in `proofs/Dockerfile` (same Lean 4.35.0).

## Moving the pin

One issue per move (the last was [#400](https://github.com/writfold-dev/writfold/issues/400),
0.6.0 to 0.9.1):

1. Rebuild the tools image with the new version (`docker/Dockerfile.tools`)
   and update `toolchains.lock.json`.
2. On one commit, run the old and the new binary with `--format json`
   (`scripts/tauten-check --any-version` for the new one) and record the
   difference in findings by rule and file. A new rule's findings are fixed
   in that change or the move waits; the baseline may shrink, never grow.
3. Regenerate `AGENTS.tauten.md` from the new version: `cargo tauten init
   --write` in a scratch workspace (it leaves an existing file alone;
   tauten-dev/tauten#86), copy it in and review the diff. Lines where
   `AGENTS.md` wins stay stated in `AGENTS.md` and above.
4. Read tauten's changelog for record or input changes; budget one full
   `scripts/release claims` run when it says inputs changed.
5. `CARGO_TAUTEN=... python3 scripts/ship_control.py` with the new version
   (no Lean): each kind of input a ship run depends on still re-runs a mutant.
6. Quality and unit gates; the commit names both versions.

## History

The sections below are the dated record of the pilot; no earlier result is
relabelled. Where they name a revision or say "not a gate", that was true
when written.

### Moving the pin to 0.9.1 (5 December 2026)

[#400](https://github.com/writfold-dev/writfold/issues/400) with
[#401](https://github.com/writfold-dev/writfold/issues/401): tauten v0.9.1
(`01bc4d37`) carries both fixes Writfold asked for. The procedure is the one
for 0.6.0 below.

- **Image.** `docker/Dockerfile.tools` installs 0.9.1; every earlier layer came
  from the build cache (the apt layer included). The new image,
  `writfold-tools@sha256:b2600cc1…`, was built under its own tag
  (`writfold-tools:tauten-091`); the admitted 0.6.0 image was not retagged.
  `scripts/gate bootstrap --tool-image` on it gives an observation that
  differs from the retained one only in the `cargo-tauten` executable
  (`ddf2eefd…`) and its `--version` line. That digest is of our `cargo
  install --locked` build, not of upstream's musl release binary
  (`705d4a25…`). The lock's image reference and ID, executable digest
  and observation digest (`0f9c9564…`) change with it (owner to confirm
  before merge). The host's `cargo-tauten` is 0.9.1 too (the release
  preflight compares it with the lock).
- **Findings.** 0.6.0 and 0.9.1 over the same tree (dev.72) with `--format
  json`: the same 2072 findings by rule, file, line and column. No new rule
  fires (0.7.0's closed dependency lists, TAU-T003, and `ureq` in TAU-A001
  find nothing here); the baseline is unchanged. What differs is TAU-R003:
  0.9.1 reports the committed record (made by 0.6.0 at `58152a6f`) stale for
  358 of 390 claims, each for a `lean:` input the narrowed rule no longer
  binds, so of the 329 kernel sites 0.6.0 showed as subsumed 53 stay
  subsumed and 276 are errors (269 owed to TAU-R003; 7 in `plan.rs` take the
  places of `plan::splice`'s baselined ones, which count by file). The first
  claims run after the move records the new keys and restores the
  subsumption; until then the quality gate's `tauten-check` fails on the
  stale record.
- **Ship plan** (`cargo tauten proofs --level ship --plan`, 0.9.1, dev.72):
  358 claims stale, 32 fresh; 594 mutants to run, 45 reused; no refusals.
  The keys most often named: `bind.Issuer` (72 claims), `account.left` (53),
  `bind.Bound` (43), `decision.Needs` (41), `account.Member` (40).
- **Replay.** `scripts/lean_bindings.py` now replays the narrowed rule by
  default (`--broad` keeps 0.6.0's). Against the same record it names the
  same 358 claims and 594 mutants as 0.9.1's plan, claim by claim, and for
  each stale claim the key 0.9.1 names is among the replay's moved keys.
- **Profile.** `cargo tauten init --write` from 0.9.1 in an empty workspace
  differs from 0.6.0's only in its header line; copied in.
- **Changelog** (0.7.0 to 0.9.1). Record format, gate protocol and flags are
  unchanged; `proofs/tauten-gate.sh` and `proofs/tauten_gate.py` are
  untouched. 0.7.0: declared bans, closed `allowed-deps` lists in every tier,
  `ureq` in the network list. 0.8.0: `check --structure-only` no longer
  reports Clippy baseline entries stale. 0.9.0: the narrowed field rule
  (tauten#124), which re-keys `lean:` inputs once; `proofs try --mutants` and
  `--theorems` take names separated by spaces or commas and refuse an
  unknown name with exit 2 before the gate (#401), so `scripts/release`'s
  `try_mutants` dropped its own comma refusal (it still passes the names
  space-separated); Lean machine lemmas Writfold does not use. 0.9.1: a
  release fix only.
- **Not yet measured:** the first ship run under 0.9.1 (which re-runs the
  594 mutants above) and how many mutants later ship runs re-run under the
  narrowed rule. Both need a recording run, which is the owner's.

### Moving the pin to 0.6.0 (4 December 2026)

[#361](https://github.com/writfold-dev/writfold/issues/361) with
[#362](https://github.com/writfold-dev/writfold/issues/362), one change so that
one full re-calibration covers both ([RFC](../rfcs/2026-12-04-release-speed-2.md)).

- **Image.** `docker/Dockerfile.tools` installs 0.6.0; every earlier layer came
  from the build cache (the apt layer included), so the distro package list is
  unchanged. The new image is `writfold-tools@sha256:1925a3bc…`; the fresh
  tool observation differs from the retained one only in the `cargo-tauten`
  executable (`467c0d9e…`) and its `--version` line. The lock's image ID,
  executable digest and observation digest change with it (owner to confirm
  before merge).
- **Findings.** 0.2.2 and 0.6.0 over the same tree (the branch before the
  move) with `--format json`: the same 2026 findings by rule, file, line and
  column, plus one: 0.6.0 reports the committed record (version 1, made by
  0.2.2 at `fa448589`) stale for all 359 claims (TAU-R003), because 0.6.0
  binds inputs a version 1 record lacks (tool identities, the gate's files),
  and so reports the 300 kernel findings 0.2.2 showed as subsumed as errors
  owed to TAU-R003. No new rule fires; the baseline is unchanged. The first
  claims run after the move (full) records version 3 and restores the
  subsumption.
- **Profile.** `cargo tauten init --write` from 0.6.0 in an empty workspace
  differs from 0.2.2's in its header line and two added paragraphs (a stale
  record subsumes nothing, TAU-R003; persisted shapes, TAU-R005); copied in.
- **Changelog.** 0.6.0 binds an exact mutant to the import cone of the
  translation files it changed when the gate reports `changed` and
  `[gate] mutant_roots` names what the mutant stage builds (tauten#92); a bare
  name in a proof file binds a declaration only when its namespace is open
  there (tauten#94); every non-Lean, non-Markdown file under `proofs/` but the
  registry, the record and `mutants.py` is bound to every claim (tauten#91);
  a record without tool identities is never reused (`unbound:tools`). Inputs
  changed: budget one full `scripts/release claims --full`.
- **What changed here so the finer binding pays** (#361): the mutant stage
  builds `Writfold` (not `Audit`, which imports it); `proofs/mutants.py`
  reports `changed` and `rebuilt`; `proofs/tauten_gate.py` passes them on with
  the tool lines and `Audit.lean`'s new `USES` lines; the laws registry and
  the core mutants moved to `laws/` (`laws/core_mutants.py`). And (#362)
  `proofs/split.py` keeps a discriminant enum with a unique last component in
  its module's own `<Module>/Types.lean`: `Types.lean` went from 1314 to 368
  lines, and the dev.65 tree re-extracted this way adds the `revision` module
  without changing any existing translation file but the umbrella.
- **Not yet measured** (acceptance of #361 and #362): each needs a recording
  run, which is the owner's `scripts/release claims --full` on the merged
  commit and the releases after it.

### Moving the pin to 0.2.2 (3 December 2026)

[#101](https://github.com/writfold-dev/writfold/issues/101), for
v0.6.0-dev.61, with no kernel change in the same milestone before it.

- **Image.** `docker/Dockerfile.tools` installs 0.2.2; every earlier layer
  came from the build cache, so the distro package list is unchanged. The
  admitted image is `writfold-tools@sha256:8b59d8a6…`; the fresh tool
  observation differs from the retained one only in the `cargo-tauten`
  executable and its `--version` line.
- **Findings.** Both binaries over the same trees with `--format json`:
  at `4e5ee1f9` (v0.6.0-dev.59, gated) 2016 findings each, identical by
  rule, severity, file, line and column, 0 errors each (300 subsumed by
  proofs); on the branch before this change, again 2016 identical findings.
  No new rule fires; the baseline is unchanged.
- **Profile.** `cargo tauten init --write` from 0.2.2 in an empty workspace
  writes an `AGENTS.tauten.md` byte-identical to the one here.
- **Changelog.** 0.2.1 binds a claim's inputs across every file under
  `proofs/Extracted/` (tauten#79, #80): the first ship run after the move
  re-runs every mutant once. It refuses an unexcused weakening (TAU-R002)
  before the gate starts (tauten#77), so `scripts/release` no longer keeps
  its own copy of that rule; its spent-`[[amend]]` and mutant-site checks
  stay. With the reach taken across files, `proofs/split.py` deletes
  Aeneas's single translation file after checking the split kept every
  declaration, and `proofs/Extracted/Aeneas/` is gone. 0.2.2 adds a
  prebuilt binary, a note when `clippy-driver` is from another Rust
  release, and keeps an interrupted gate's finished calibrations.
- **Not yet measured** (the rest of #101's acceptance): a ship and a full
  record of one commit compared claim by claim, the ship run's
  re-calibration count, a callee edit in one module staling its caller's
  claim, and a version-only bump re-running 0 mutants. Each needs a
  recording run, which is the release's `scripts/release claims`.

### The pilot's head (20 November 2026)

Status: **merged into main on 20 November 2026; a pilot, not a gate.**
The lint pilot (`scripts/tauten-check`, `tauten-baseline.json`) and the
proof claims inventory (`proofs/claims.toml`, `proofs/claims.json`) are both
on main. Neither is part of `scripts/gate` and neither produces a release
receipt; the quality and unit gates are the only required receipts.
tauten is a strictness profile for agent-written Rust: each crate declares a
tier, and `cargo tauten check` applies that tier's rules (clippy lints plus
tauten's own structural checks). This page records the tiers, what the first
run found, what was fixed, what was accepted into the baseline and why, and
the path to tightening it.

- Tools (two revisions, for two jobs; see [Which tauten does what](#which-tauten-does-what)):
  the lint pilot needs `cargo-tauten` from tauten main at or after `3b7512e`;
  refreshing `proofs/claims.json` needs a build with the `proofs`
  subcommand (tauten main `a08964f` or later; 0.0.1 on crates.io has
  neither the baseline fixes nor `proofs`).
- Run: `scripts/tauten-check` (set `CARGO_TAUTEN` if `cargo-tauten` is not on
  `PATH`). It is not part of `scripts/gate` and produces no receipt.
- Agent profile: [`AGENTS.tauten.md`](../../AGENTS.tauten.md), written by
  `cargo tauten init`. Where it disagrees with `AGENTS.md`, `AGENTS.md` wins.

### Which tauten does what

Recorded 21 November 2026 ([#47](https://github.com/writfold-dev/writfold/issues/47)).

| Job | Files | Revision | Mandatory? |
|---|---|---|---|
| Lint pilot: `scripts/tauten-check` | `tauten-baseline.json` | tauten main at or after `3b7512e` (any later main build also works while the baseline holds; 0.0.4 and later add TAU-H001, see below) | No. Non-gating: a new error-level finding fails the script, not a gate. Do not grow the baseline to pass a task. |
| Proof claims: `cargo tauten proofs` | `proofs/claims.json` (from `proofs/claims.toml`) | a build with `proofs`: `a08964f` (stage 2b), `ca17666` (stage 2c); later runs (dev.11, dev.12, the #54 cleanup) used local tauten main builds whose revision was not recorded | Freshness is mandatory for the lint pilot to subsume kernel findings: any edit under `crates/writfold-core/` or `proofs/` stales every claim until the command reruns. The proofs gate itself (`proofs/gate.sh`, `docs/writfold/aeneas.md`) is what AGENTS.md requires; claims.json is its recorded result. |

How to obtain each: clone `tauten-dev/tauten`, check out the revision, and
`cargo build --release -p cargo-tauten`; point `CARGO_TAUTEN` at
`target/release/cargo-tauten`. From now on a commit that refreshes
`proofs/claims.json` names the tauten revision (`git -C <tauten> rev-parse
--short HEAD`) in its message.

**Moving the pin to 0.0.5** (ship-level proofs, `proofs try`), done for v0.6.0-dev.15: the lint pilot and the proof claims both use tauten main at `eb1b594` (0.0.5 plus the TAU-X001 fix for shared test modules, which 0.0.5 itself lacks), and `[profile.release]` sets `overflow-checks = true` (owner decision, #73). History of the decision: [#62](https://github.com/writfold-dev/writfold/issues/62), blocked on
tauten-dev/tauten#59 (TAU-X001 on the reasoned `#![allow(dead_code)]` of test
modules shared by several targets) and on the owner's decision about
`overflow-checks = true` in the release profile, which TAU-H001 requires. That
decision changes the shipped binary (an overflow outside the proved kernel
would abort instead of wrapping); correcting this page does not make it.

### Tiers

| Crate | Tier | Why |
|---|---|---|
| `writfold-core` | `kernel` | Already `#![no_std]` + `alloc`, no dependencies, no IO, no floats, no trait objects; its decisions are extracted by Charon/Aeneas and proved in Lean. It meets the kernel's structural rules (K003 no_std, T003 no dependencies) as it stands. |
| `writfold-domain` | `core` | No ambient IO. Since 21 November 2026 (#54) plain Rust with no dependencies: the checked values the runtime, the KB and the sources codec pass between them; the Verus-annotated code was removed. |
| `writfold-sources` | `core` | Pure byte-preserving parsers/codecs; no ambient IO. (Its Splicery adapter and the `tuft` crate were removed on 21 November 2026.) |
| `writfold-records` | `core` | What one file's bytes mean, with no IO: the paths' kinds, the facts and the decoders moved out of `writfold-kb` (#104). Pure (`effects = []` in `tauten.v2.toml`), crate-level `deny(clippy::indexing_slicing, clippy::arithmetic_side_effects)`, and bounded decoder checks in `crates/writfold-records/src/parse/bounded.rs`. |
| `writfold-runtime` | `edge` | Runs Git and child processes (`std::process::Command`, rustix `fs`/`process`), reads the clock. It is the adapter layer. |
| `writfold-kb` | `edge` | Does direct file IO (`std::fs`, SQLite) and Git through `writfold-runtime`. Run as `core` in the dry run it produced over a thousand ambient-authority findings. |
| `writfold-app` | `edge` | The verb front end over `writfold-kb`. |
| `writfold-harness` | `core` | The harness engine (scaffold, #463): a step function over events. No clock, file, process, network or terminal; time arrives as a `Tick` event. |
| `writfold-harness-view` | `core` | The harness presentation model (scaffold, #463): scene, layout, damage and frame pacing as plain data. The terminal is the application's. |
| `writfold` | `edge` | The binary: `main`, environment, stdout/stderr. |
| `writfold-xtask` | `edge` | Build tooling: reads the workspace and runs cargo. |

Dependencies point inward (edge → core → kernel); tauten's T002 reports no
violation.

**Decision logic that could later leave `writfold-kb`.** `writfold-kb` is
edge only because it mixes IO with decisions. Candidates for a pure core
crate (or for `writfold-core`, which already holds the proved kernels these
call): record parsing (`parse/`, `defs/`, `plan/template.rs`, gate
definition and receipt parsing in `gate/receipt.rs` and `gate/places.rs`),
the index build from already-read inputs (`index/build`), delta
computation over two snapshots (`delta/`), and rendering of verb outputs.
The IO that would stay at the edge: workspace discovery, Git calls,
`write/atomic.rs` (the `KbWrite` protocol), the SQLite file lifecycle and
hooks. Moving any of them is design work, not part of this pilot.

### Counts

Error-level findings by rule (warnings were 2,130 before and after; 1,047 of
them are TAU-D001 documentation):

| Rule | What | Before | After | Accepted in baseline |
|---|---|---:|---:|---:|
| TAU-N001 | unchecked arithmetic | 296 | 296 | 296 |
| TAU-P003 | indexing/slicing that can panic | 267 | 267 | 267 |
| TAU-E001 | `map_err(\|_\| …)` discards the error | 48 | 48 | 48 |
| TAU-E003 | `let _ =` over a `#[must_use]` value | 30 | 11 | 11 |
| TAU-M001 | wildcard arm over an owned enum | 29 | 29 | 29 |
| TAU-X001 | `#[allow]` instead of reasoned `#[expect]` | 23 | 9 | 9 |
| TAU-N002 | lossy `as` | 19 | 19 | 19 |
| **Total** | | **712** | **679** | **679** |

After the proof claims (below): 130 of these (N001 57, P003 73) are
subsumed by proofs, and the baseline accepts 549 (N001 239, P003 194).
After the total helpers (stage 2c, below): 142 are subsumed (N001 69,
P003 73), 10 P003 are gone from the source, and the baseline accepts 527
(N001 227, P003 184).

By crate after the fixes: `writfold-core` 248, `writfold-domain` 155,
`tuft` 129, `writfold-sources` 103, `writfold-runtime` 26, `writfold-kb` 17,
`writfold-xtask` 1; `writfold` and `writfold-app` have none (`writfold-tui` was removed on 18 December 2026, #487).
(The 754 of the dry run used assumed tiers and an older tauten.)
The counts are from tauten 443282d. tauten 3b7512e also reports file-level
`#![allow]`, which added 12 X001 findings in `writfold-core` before fix 5
below and none after it, so the 679 stands.

### What was fixed

1. **Reasons for deliberate discards (E003, 19 sites).** Each `let _ =` over a
   must-use value in `writfold`, `writfold-runtime` and `writfold-kb` (outside
   frozen components) now carries
   `#[expect(clippy::let_underscore_must_use, reason = "...")]` on the
   statement: Drop-time unlocks and cleanup, best-effort temporaries in
   `write/atomic.rs`, the session mark in hooks, and the final writes to
   stdout/stderr in `main`.
2. **A real one in `index::build_file`.** It ignored every error removing its
   target and then opened that path, so a file it failed to remove (for
   example permission denied) would have been built into, mixing old rows with
   new. It now ignores only `NotFound` and propagates anything else. No new
   test: the failing case needs a non-root permission setup that the root
   test container would not exercise.
3. **Reasons on shared test helpers (X001, 14 sites).** Modules included by
   several test binaries keep `#![allow(dead_code)]`, now with a reason;
   `#[expect]` would be unfulfilled in binaries that use every helper.
   `guard_status/helpers.rs` states it once instead of at three `#[path]`
   includes.
4. **writfold-xtask read `#[expect(...)]` as `Option::expect`.** The
   `production-panic` path rule walked attribute paths, so any reasoned lint
   expectation failed the quality gate. Attribute paths named `expect` are no
   longer walked; the attribute policy check (`unsafe-allowance`, which
   rejects `#[expect(clippy::unwrap_used)]` in production code) still runs.
   Four calibrations were added to `scripts/writfold_quality.py` and checked
   by running `writfold-xtask quality` on each fixture by hand.
5. **writfold-core's crate-level `#![allow]` became `#![expect]`.** tauten
   3b7512e reports file-level `#![allow]` under X001 (12 findings here, one
   per listed lint plus a bogus one, see below). Of the eleven allowed lints
   only five fire (`redundant_pattern_matching`, `match_like_matches_macro`,
   `question_mark`, `manual_filter`, `manual_map`, one site each in `assess`,
   `delivery`, `find` and `verdict::recorded`); those five are now a reasoned
   `#![expect]` and the six that never fired are gone, since an unfulfilled
   expectation warns. It stays crate-level on purpose: an item attribute in
   an extracted module would shift the source lines recorded in
   `proofs/Extracted` (which records no `lib.rs` spans). No kernel function
   changed; `cargo build -p writfold-core` and both clippy runs are clean.
   This fix never entered the baseline (the finding did not exist when it was
   recorded), so the baseline is unchanged.

Not touched: anything in Tuft, Weft (`gate/assessed`, `tests/assessed`) or
Splicery (`kb edit`, `splicery_refusal`), which are frozen; and any function
in `writfold-core`.

### What is baselined and why

`tauten-baseline.json` accepts the 679 findings above, keyed by rule, crate
and file without line numbers. A new error anywhere fails the check; a fixed
one leaves a stale slot (TAU-R001) until the baseline is re-recorded, and
the baseline can only shrink unless `--allow-increase` is passed. Exercised:
adding an index, an addition and a discard to `writfold-sources` gave three
new errors with the baseline in place.

| Group | Count | Why it is not fixed here |
|---|---:|---|
| `writfold-core` N001/P003 inside the extraction roots (`start_from`) | 7 (142 of 159 now subsumed by proofs and 10 removed; see "Proof claims" and "Total helpers") | `plan::splice` only: its theorems need `nodes.len() + count ≤ usize::MAX`, and past that bound it does panic (the inserted length overflows `usize`). That is real behaviour, not a missing proof, so it was left alone: a total `splice` would have to choose a result for a run graph longer than memory can hold, which is no improvement on a panic. |
| `writfold-core` M001 inside the extraction roots | 11 | Not subsumed by proofs (exhaustiveness is about future variants, not runtime failure), but a fix changes extracted kernel code (`decision.rs` has 8). Recorded for the owner; do with the next proved change to those kernels. |
| `writfold-core` outside the extraction roots | 78 (N001 54, P003 23, M001 1) | Text plumbing that `AGENTS.md` keeps tested-only: `diag` rendering, `command`'s reader, `walk`, `decision::State::parse`, `verdict::locate::locate`. Fixable without proofs, but it is in the kernel crate and some may be reachable from extracted items; check reachability first. |
| `writfold-domain` | 155 (130 in `verus!` files) | Verus-annotated legacy code; editing inside `verus!` with `ensures` clauses needs a Verus run to stay coherent. The owner should decide whether this code shrinks before it is tightened. |
| `writfold-sources` parsers | 92 | Byte-offset parsers, tested-only by policy; real work (checked ops, `get`) with property tests. First candidate for stage 3. |
| `writfold-sources::splicery_refusal` | 11 | Splicery (frozen). |
| `tuft` | 129 | Frozen. |
| Weft and Splicery in `writfold-kb` | 6 (X001 3, E003 1, E001 2 in `edit/`) | Frozen. |
| E001 in `writfold-runtime`, `writfold-kb`, `writfold-xtask` | 38 | Deliberate translations into closed error enums of errors that carry nothing more (`TryFromIntError`, `Utf8Error`, `TryReserveError`), values that are not errors (`binary_search`'s insertion index, `fetch_update`'s previous value), and in tests a `PoisonError` holding a guard or a thread's panic payload. A few IO cases (`write/atomic.rs` reporting any read failure as "is gone") are worth a closer look; changing them changes user-visible messages. |

The cleanup of 21 November 2026 (#54) removed the files behind the Tuft, Splicery, Weft and Verus rows above (and the runtime's staged writes). Their baseline entries were deleted, never re-recorded: the baseline went from 527 accepted findings to 217, and the check's warnings from 2,171 to 1,275, with no new finding outside the kernel. The rows stay as the record of that day.

### Proof claims (stage 2b, 19 November 2026)

`cargo tauten check` reports an arithmetic (TAU-N001) or indexing (TAU-P003)
finding in a kernel crate as "subsumed by proof" when the enclosing function
has a claim in `proofs/claims.json` that the last `cargo tauten proofs` run
recorded `proved`, with a `total` theorem (`∀ args, f args ⦃ _ ⦄`, no
hypotheses: Aeneas's `⦃ ⦄` is false for a panic, an overflow or an
out-of-bounds access), for exactly the current sources (fingerprint of
`crates/writfold-core/` and `proofs/`). Tool: `cargo-tauten` from tauten main
at `a08964f`.

**Result.** 151 claims, all `proved` (gate run of 96 minutes: drift,
`lake build`, axiom audit, 232 mutants). 145 have a total theorem. Of the
159 baselined N001/P003 findings in the extraction roots, **130 are
subsumed** (N001 57, P003 73) and 29 remain (table above). The other 77
writfold-core N001/P003 findings are in code that is not translated
(`diag`, `command::invoke`, `command::command`, `decision::State::parse`,
`verdict::locate::locate`, `walk::walk`) and stay baselined. The baseline
went from 679 to 549 accepted findings; the check passes with 0 errors,
130 subsumed.

**What was added (no kernel or existing theorem changed).**

| File | Role |
|---|---|
| `proofs/claims.toml` | One `[[claim]]` per function: its theorems, `total`, `subsumes = ["TAU-N001", "TAU-P003"]` (only with `total`) and the mutants that break its theorems. The gate command is the adapter below. |
| `proofs/claims.json` | Written by `cargo tauten proofs`; committed, reviewed like the baseline. |
| `proofs/tauten-gate.sh` | Host side: checks Docker, builds the proofs image from this tree (`docker build --target gate`, as in `aeneas.md`), runs the adapter with `--network none`. |
| `proofs/tauten_gate.py` | In the image: runs the unchanged `proofs/gate.sh` and turns what it printed into `TAUTEN-PROOFS` lines (stages reached, each `AXIOMS` line, each `calibration:` or `FAIL` line of `mutants.py`), then runs `proofs/Total.lean`. A stage gate.sh did not reach is `fail`. |
| `proofs/Total.lean` | tauten's template check of the total shape (`totalOver`), over `Writfold.Core`, printing `TOTAL` (and `SPEC` for triples with hypotheses). `proofs/total_check.py` compares its `TOTAL` lines with every claim's `total` in the gate, before any mutant; the release preflight's `claim-total` compares from the text. |
| `laws/claims_coverage.py` | Since v0.6.0-dev.19 (#124): every theorem `Audit.lean` requires is in a claim or in `laws/unclaimed.txt`, a backlog that only shrinks. It runs in the quality gate. The backlog is empty since v0.6.0-dev.40 (#102): 957 of 957 required theorems are claimed, each new claim with a mutant that breaks one of its theorems; a theorem about a function's Lean model is in that function's claim. It replaces `proofs/tauten_claims.py`, a drafter that had not matched `claims.toml` since 19 November and was deleted. New claims are written by hand. |
| `Pin.lean`, `Bind.lean` | `holds_from_total`, `answered_from_total`: the two functions whose loop specs need a prefix hypothesis now also have a hypothesis-free no-failure theorem (5 findings). |
| `mutants.py`, `Audit.lean` | 10 mutants: two out-of-bounds reads that must break the new total theorems, and eight skips-last mutants for loops no mutant broke (`any_stale`, `idle::newest`, `policy::{any_unpinned, any_waived, any_attested, any_open, all_passed}`, `best_recorded`; 17 findings), since a claim needs a killed mutant. Their theorems joined the required claims. |

**Workflow.**

```sh
docker build -f proofs/Dockerfile --target gate -t writfold-proofs:tauten .
docker run --rm --network none writfold-proofs:tauten \
    sh -c 'cd proofs && lake build >&2 && lake env lean Total.lean' > /tmp/total.txt
python3 laws/claims_coverage.py                    # every required theorem claimed or in the backlog
scripts/release claims                               # spent amends and mutant sites, then `cargo tauten proofs --level ship`; writes proofs/claims.json
scripts/release claims --full                        # every mutant (~1.5 h): before a stable tag, once per milestone
scripts/release cut VERSION                          # the whole release in one resumable command (#368): claims in a worktree beside the build and unit gate
scripts/tauten-check                                 # subsumed findings are warnings
cargo tauten baseline                                # only after the claims are proved
```

Any edit under `crates/writfold-core/` or `proofs/` (including
`claims.toml`) makes every claim stale: the 142 subsumed findings return
as errors and the check fails until `cargo tauten proofs` runs again. That
is the intended binding, and its cost here is a full gate run.

**Owner decisions (19 November 2026).** The owner accepted the 10 mutants
and required claims added for stage 2b, and accepts a full claims re-run
(`cargo tauten proofs`, about 1h45 now) after every kernel or proofs edit
for now, rather than a finer fingerprint.

**Ship level (22 November 2026,
[release-speed RFC](../rfcs/2026-11-22-release-speed.md)).** Pre-releases
record claims at the ship level. `[gate] try` passes `--only a,b` down to
`proofs/mutants.py`, so only the mutants of claims whose recorded inputs
changed are re-run. A claim's inputs are:
- its extracted definitions;
- the Lean files it imports;
- its mutants;
- a `toolchain` text that includes the whole `[gate]` table.

So editing `[gate]` stales every claim once (adopting `try` did;
[tauten#78](https://github.com/tauten-dev/tauten/issues/78)). Dropping a
mutant or theorem from a recorded claim needs an `[[amend]]` with a reason.
tauten checks this only after the gate has run
([tauten#77](https://github.com/tauten-dev/tauten/issues/77)), so
`scripts/release claims` checks it first.

**A failed core mutant records nothing (23 December 2026).** tauten judges a claim by its own mutants, and no claim lists a core mutant, so in v0.6.0-dev.87's first claims run two `FAIL core` lines ended in a recorded proof, and `--stale` then named neither again. `proofs/tauten_gate.py` now reports each such line and fails a `preflight` stage, on which tauten writes nothing and exits 1.

**One command (4 December 2026, #366 to #368).** `scripts/release cut VERSION`
runs a release from `main`: `scripts/release preflight` first (the pinned
cargo-tauten on `PATH`, `tauten-check`, the mutant sites, spent amends and
the rest of the cheap refusals, before the long step; `claims` runs it too),
then the claims run in a detached worktree at the release commit, side by
side with the release build and the unit gate, then the claims commit, a
`tauten-check` on the new record and the quality gate. Each step is skipped
when its result is already there (for the claims step: a record made at or
after the release commit with nothing it binds moved since), and the step
table is kept in `~/.cache/writfold-release/cut-vX/steps.json`
(`scripts/release status`).

### Total helpers (stage 2c, 19 November 2026)

The owner chose to make the four helpers whose theorems needed a
precondition total, rather than ask tauten for caller credit (finding 6).
Each now reads through `get` and handles `None`, and guards the arithmetic
the precondition used to justify; on every input the old precondition
allowed it does exactly what it did (the old theorems are kept and still
hold), and outside it the result is the conservative one:

| Function | Out-of-precondition behaviour now (was: panic) | Theorems added |
|---|---|---|
| `idle::newer` | A position past the end has no stamp: never newer (`false`). | `newer_total`, `newer_past_end` |
| `verdict::recorded::better` | An `index` past the end keeps the best so far; a best so far past the end is replaced by any usable statement (as if there were none). | `better_total`, `better_past_end` |
| `scope::char_step` | A `*` stretch from a cursor whose `at` is outside the pattern or `from` outside the text is no match (`Done(false)`), instead of `at + 1`/`from + 1` overflowing. | `char_step_total`, `char_step_outside` |
| `scope::path_step` | The same one level up, for `**`. | `path_step_total`, `path_step_outside` |

No public behaviour of writfold changed: the helpers are called only by
`newest`, `best_recorded`, `segment` and `segments`, which pass only
in-precondition arguments (their theorems are unchanged). New unit tests
pin the out-of-precondition results (`newer_past_the_end_is_false`,
`better_past_the_end_never_panics`, `cursors_outside_the_input_are_no_match`).

Proof side: `proofs/Writfold/Get.lean` (`slice_get_ok`: Aeneas's
`<[T]>::get` at a `usize` is `ok s.val[i]?`, no axiom), re-proved
`newer_spec`, `better_spec`, `char_step_spec`, `path_step_spec`, the eight
theorems above (all in `Audit.lean`'s required claims), and four new
mutants, each of which reintroduces the old failure outside the
precondition and is rejected by the total theorem (and the matching
`_past_end`/`_outside` theorem) but not by the precondition spec:
`newer-reads-past-end`, `better-past-end-underflows`,
`char-step-stretches-out`, `path-step-stretches-out`. Six existing mutants
were re-targeted to the new source text with the same intent
(`segment-no-backtrack`, `star-needs-a-char`, `globstar-needs-a-segment`,
`segments-accept-trailing`, which now also breaks `path_step_outside`,
`better-tie-takes-later`, `newest-last-of-equal`).

**Result.** Gate run through the adapter (`cargo tauten proofs`, tauten
main `ca17666`): 105 minutes, drift check clean, `lake build`, axiom audit
of 674 theorems (382 required claims), 236 mutants calibrated; 151 claims,
all `proved`, 149 with a total theorem (the two without: `splice` and
`fact`). Of the 29 findings left by stage 2b, 22 are resolved: the 12
N001 (`c.i + 1`, `c.at + 1`, ... in the two step functions) are subsumed by
the new total theorems, and the 10 P003 (`newer` 1, `better` 3,
`char_step` 3, `path_step` 3) no longer exist, since the source now uses
`get`. `scripts/tauten-check` passes with 0 errors, 142 subsumed, 527
accepted by the baseline; the same result with tauten main `bbb20eb`
(0.0.3).

### Findings about tauten

Reported for tauten; nothing in tauten was changed.

1. **Inner `#![allow(lint, reason)]` escaped X001 and X004** (fixed in tauten 3b7512e; X001 now reports file-level allowances in `src/`; the reasoned `#![allow(dead_code)]` in shared test helpers is still accepted). `clippy::allow_attributes` checks only outer attributes, and X004 inspects only profile lints. So `writfold-core`'s crate-level `#![allow(clippy::needless_range_loop, …, reason = "…")]` passes a kernel crate whose profile says "no lint exceptions at all". Repro: a kernel crate with `#![no_std] #![allow(clippy::needless_return, reason = "x")] pub fn f() -> u8 { return 1; }` reports nothing. For writfold these allowances are legitimate (Aeneas-friendly shapes), so the kernel tier needs a stated way to admit them, not just a detection fix.
2. **E001 false positives** (now a documented gap in tauten's MAPPING.md: use a reasoned `#[expect]`). `clippy::map_err_ignore` fires where the discarded value is not an error or cannot be kept. Repro (core tier): `pub fn f(v: &[u8]) -> Result<usize, E> { v.binary_search(&1).map_err(|_| E::Missing) }`. Same for `AtomicUsize::fetch_update`, `Mutex::lock` (`PoisonError<Guard>` cannot become a `'static` source), and `JoinHandle::join` (panic payload).
3. **E002 is narrower than its text** (now a documented gap in MAPPING.md). It is `clippy::result_unit_err`, which fires only for exported functions: `pub fn probe() -> Result<u8, ()>` in a private module of a core crate is not reported, and `anyhow::Error` is not covered by that lint.
4. **X001 splits a reason string at commas** (tauten 3b7512e). Text after a comma inside `reason = "..."` is read as a lint name: `#![allow(clippy::needless_return, reason = "a, b c")]` reports a second finding for a "lint" named `bc"` (spaces dropped, closing quote kept). On writfold-core's old attribute it produced `#![allow(indexedloopsandpushes…)]`.
5. **Adoption friction, not bugs.** rustfmt expands every `#[expect(.., reason = "..")]` to four lines (19 statement-level exceptions added 76 lines); the agent profile's "do not add `#[allow]`" has no answer for helper modules shared by several test binaries; and a project's own checker may treat `expect` as a panic (writfold-xtask did, fixed above).

6. **No credit for helpers with preconditions** (gap, by design). Subsumption is per function and needs a hypothesis-free `total` theorem, so a helper proved only under its callers' precondition keeps its findings even when every caller is proved total. 29 writfold findings stayed for this reason after stage 2b; stage 2c made the four helpers total instead, so none stay now. Repro (kernel tier): `pub fn pick(v: &[u8], i: usize) -> u8 { v[i] }` with `pick_spec (h : i < v.len) : pick v i ⦃ _ ⦄` and `pub fn first(v: &[u8]) -> u8 { if v.is_empty() { 0 } else { pick(v, 0) } }` with a total `first_spec`: the P003 in `pick` is an error. For a `pub` helper this is correct (an outside caller can panic it); for a private helper tauten could credit a precondition theorem when every caller in the crate is claimed total. Writfold's four helpers were `pub` but used only inside the crate.
7. **The total-shape check lives in project code.** `cargo tauten proofs` trusts `{"total": …}` lines; the shape check is the template's `Audit.lean`. A project with its own Lean layout must reproduce it (writfold: `proofs/Total.lean`, a copy of `totalOver` over `Writfold.Core`, because the template assumes a `Proofs` library). A gate that printed a `total` line for any theorem would be believed; only review of the adapter guards against that. Worth stating in tauten's TRUST.md.
8. **The fingerprint is coarse and misses an input.** It covers the whole crate directory and all of `proofs/`, so editing untranslated `diag` rendering, a test, or `claims.toml` itself stales all 151 claims (here a 96-minute rerun). It does not cover the workspace `Cargo.toml`, which `proofs/extract.sh` copies into the translation (inherited `edition` and package keys): an edit there leaves the claims fresh. Read from `current_fingerprints` in `cargo-tauten/src/proofs.rs` (not run): only member directories and `proofs/` are hashed. Fixed in tauten `f1612e7`: the workspace manifest and toolchain pin are now hashed too (the stage 2c claims were recorded under it). The coarseness stands: stage 2c's new unit tests alone would have staled every claim.
9. **Mutant semantics differ.** tauten's template counts a theorem as broken when its proof fails or it depends on `sorry`; writfold's `mutants.py` counts direct failures only and requires the exact named set. The adapter reports writfold's narrower set, which is conservative (for example `newest-last-of-equal` breaks `newer_spec`; under tauten's rule it would also break `newest_loop_spec`, which uses it), but it is why eight mutants had to be added.
10. **The `total` shape is not too strict for writfold.** 229 theorems already had it (most `*_spec` triples are hypothesis-free); only loop helpers and index-taking helpers did not.

### State on 27 November 2026 and the plan from here

Measured on `main` at `9afa5942` with `cargo-tauten` 0.2.0 (crates.io):
`scripts/tauten-check` exits 1 with 188 errors, 217 accepted by the
baseline. 182 are kernel TAU-N001/TAU-P003 findings that are errors only
because `proofs/claims.json` is still the dev.20 record (`9095a233`, 180
claims) while seven later commits changed `crates/writfold-core/` and
`proofs/` (195 claims in `claims.toml`). Six are new edge findings
(`deliver/vale.rs`, two test files, `tests/units_support/mod.rs`). Three
spent `[[amend]]` entries print TAU-R002. The sections above and the path
below are history; the end state and the ordered steps are in the
[adoption RFC](../rfcs/2026-11-27-tauten-adoption.md), tracked in
[#171](https://github.com/writfold-dev/writfold/issues/171).

### Path to stage 3 (superseded)

Replaced on 28 November 2026 by the [adoption RFC](../rfcs/2026-11-27-tauten-adoption.md)'s
rollout table and [#171](https://github.com/writfold-dev/writfold/issues/171).

### 1 December 2026: no baseline entries outside the kernel

[#177](https://github.com/writfold-dev/writfold/issues/177): `writfold-sources`,
`writfold-runtime` and `writfold-kb` have no entries in `tauten-baseline.json`.
The 30 TAU-E001 sites were decided one by one (three refusals now carry the
source error, the rest are `#[expect(clippy::map_err_ignore, reason = ...)]`),
and the 92 parser findings were removed with `slice::from`, `slice::to`,
`slice::span` (`get`-based views), saturating arithmetic and `try_from`. From
now on any error in these crates fails the gate with no baseline to hide in.
Only `writfold-core` entries remain ([#103](https://github.com/writfold-dev/writfold/issues/103)).

### Re-admitting the tools image (13 December 2026)

[#416](https://github.com/writfold-dev/writfold/issues/416). The old image
was no longer present. The owner approved `writfold-tools@sha256:2ba7c1c9…`
after bootstrap observation. The upstream TLAPM prerelease now reports
`3d9a552`; 31 Ubuntu packages changed, including the GCC patch release.
The locked rebuild of cargo-tauten 0.9.1 changed its executable digest, not
its version. Rust and Git are unchanged. The lock and retained inventory
identify this replacement; observation does not qualify a release.

### Re-admitting the tools image (4 December 2026)

[#360](https://github.com/writfold-dev/writfold/issues/360). A pruned Docker store removed the admitted image, and the rebuild could not reproduce it: the pinned tlapm 1.6.0-pre asset is a moving pre-release and is now served with another digest (owner: pin it), and the base image's apt mirrors had moved on by 40 Ubuntu patch updates. The admitted image is now `writfold-tools@sha256:dc233417…`; the fresh observation differs from the retained one in `distro_packages`, and in the git, java, python and tlaps executables. cargo-tauten and the Rust toolchain are unchanged. Git's executable digest is pinned in `crates/writfold-runtime/tests/git/support.rs`; it now matches this host's git too, so those seven tests pass on the host again.
