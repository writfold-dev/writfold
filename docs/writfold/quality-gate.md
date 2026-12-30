# Rust quality gate

## Running the gates

[Releases](../../CONTRIBUTING.md#cutting-a-pre-release-owner) require
satisfied quality and unit receipts. Routine pushes to `main` do not require
these gates, a local proofs run or a claims refresh. Quality still refuses a
stale `proofs/claims.json`: refresh it with `scripts/release claims` and
commit the record before running quality.

To run the gates voluntarily, use `main` itself (never an agent worktree),
after `git ls-files -z | xargs -0 touch`:

```sh
scripts/gate quality --receipt /outside/the/checkout/quality.json
scripts/gate unit --receipt /outside/the/checkout/unit.json
```

Each checkout has its own cargo target volume,
`writfold-<folder>-<8 hex of its path>-rust-1.98.0-target`, labelled
`workstation.worktree=<path>`; the machine's daily tidy removes it once the
path is gone (`docker compose` without the gate uses `manual`). The registry
and Git caches are shared. So the first gate in a checkout builds from cold.
Gate builds keep no incremental cache and no debug info.

Quality runs whole-workspace Tauten by checking all workspace-scope structural
rules (`--structure-only`) plus all workspace members in parallel via
`--package` (`PACKAGE_WORKERS = 3`, heaviest crates first, RFC
`2026-12-27-release-speed-3`, #1890), records the workspace result, and then
runs the four calibrations in parallel scoped by `--package` (`writfold` for
the clean committed copy and outward-layer check, `writfold-sources` for the
unchecked-add and stale-record checks) so they fit comfortably inside the
12 GiB container (#1874, #1890). A stale proof record still stops the lint
checks.

or, recording KB receipts, `writfold kb gate run quality|unit` with the
definitions in `.writfold/gates/`; `writfold kb gate lines` prints the lines
for the commit message. `scripts/gate` (`scripts/writfold_gate.py` with
`scripts/writfold_evidence.py`) does, in order:

1. Snapshots every tracked and non-ignored untracked path, and digests the
   gate definition (the gate scripts, `compose.yaml`, the receipt schema and
   everything under `qualification/`, `scripts/` and `docker/`) and the
   fixtures (`fixtures/`).
2. Checks that the adopted playbook checkout
   (`~/.local/share/writfold/references/playbook-e7d991e`, or `--playbook`)
   is clean and at the pinned commit.
3. Runs `scripts/writfold_preflight.py`, which checks the operator's Docker
   storage binding and admission floors against `qualification/resources.json`.
4. Admits the tool image named in `toolchains.lock.json`: the local image ID
   must match the lock, and a fresh run of `scripts/writfold_tools.py` in the
   Compose `reference` service must equal
   `qualification/toolchain-observation.json` byte for byte.
5. Runs the Compose service offline: `quality` (the producer below) or `unit`
   (`cargo test --workspace --locked --offline`, counting each test as an
   obligation; any ignored test is a skip and fails the gate).
6. Re-snapshots the checkout (any change during the run fails it), validates
   the receipt against `qualification/gate-receipt.schema.json` and publishes
   it, read-only, at `--receipt`, which must lie outside the checkout. The
   attempt directory beside it keeps every log.

`scripts/gate bootstrap` builds and observes the tool image; `scripts/gate
build` builds the static musl binary in the same image. A change to any
definition input changes the digest, so earlier receipts no longer match.

## The quality producer

The development-only `writfold-xtask` crate implements syntax and Cargo graph checks. It is not a runtime dependency or a proof verifier. The producer is:

```sh
python3 scripts/writfold_quality.py --root /work/writfold --evidence /evidence
```

Run it in the admitted, offline Compose `quality` service. Source may be mounted read-only. `CARGO_TARGET_DIR` defaults to `/cache/target/quality`; generated calibration workspaces and their lockfiles are isolated beneath the evidence directory, never added to the product workspace. Each command has a 900-second default timeout (`--timeout` changes it).

## Required obligations

- `cargo fmt --all -- --check`.
- `cargo clippy --workspace --all-targets --locked --offline -- -Dwarnings`, for default and all-feature configurations.
- An offline, locked build of `writfold-xtask`.
- `cargo metadata --format-version 1 --all-features --locked --offline`, without a host-only platform filter; both declared dependency kinds and actual resolved package identities are inspected.
- Syntax, module/function budgets, dependency direction, IO boundaries, unsafe and production error-path checks.
- TOML-parsed manifest lint policy: every actual workspace member must inherit or explicitly declare `unsafe_code = "forbid"`, with positive/negative isolated manifest controls.
- Component boundaries inside each crate (below), with calibrations on copies of `writfold-kb`: an upward `use` in `parse/`, a listed edge the code does not have, and a reference under `cfg(test)`.
- Positive and negative checker calibrations, including generated macro bodies.
- Conditional attributes and macro-supplied metadata are inspected; `matches!` guards, repeated `vec!` expressions and JSON-embedded Rust cannot hide executable bodies.
- Actual consumer compilations against `writfold-domain`: matching positive controls and wrong-identity/revision/unit negative controls (`ContentDigest` for a `GitObjectId`, `DesignRevision` for a `ProposalMaterialRevision`, `ByteCount` for a `GitObjectFormat`). Rejection requires exactly one rustc error, `E0308`, with the primary span on the intended argument and both expected and supplied nominal types in the diagnostic. Unrelated compiler/tool/dependency failures cannot satisfy these checks.
- Diagnostic text plumbing (`diag/{lines,render,snippet,suggest}`, `Report`, `Diagnostic`, `CODES`) lives in `writfold-domain` (#1404); only `diag::blocks` stays in `writfold-core`, so editing a diagnostic's wording changes no file under `crates/writfold-core` and does not trigger a core proof run.
- `toml-subset` (#336, with `toml-subset-self-test`): `scripts/toml_subset.py` runs `crates/writfold-kb/tests/toml_subset.rs`, which reads the grammar corpus, the well-formedness fixtures, random documents of the L0 grammar and each of them cut short with the shipped reader, and reads each again with Python's `tomllib`: a document the reader accepts that TOML refuses or reads differently fails the step, as does a refusal with no diagnostic. TOML the subset refuses is counted (`outside_subset=`). Tested, not proved.
- `mutant-sites` and `core-mutant-sites` (#92, #361): every kernel mutant's site in `proofs/mutants.py` and every core mutant's in `laws/core_mutants.py` matches its file exactly once, no name is used twice, and every calculus claim is named by a core mutant or derived. `mutant-cones-self-test` checks `scripts/mutant_cones.py`, the import-cone replay `scripts/release claims` prints before a claims run (and its `--exposed` list of mutants a change newly exposes a file to, #401), `lean-bindings-self-test` checks `scripts/lean_bindings.py`, the replay of each claim's `lean:` inputs it prints too (#400), and `core-mutant-cones-self-test` checks `laws/core_mutants.py --stale`, which picks the core mutants a ship run calibrates (#390). The law checks (`claims-coverage`, `law-coverage`, `laws-page`, `law-coverage-tests`) run from `laws/`.
- `bounded-record` (#1390, with `bounded-tests`): `scripts/bounded check`, which starts no tool. Every model and configuration under `spec/` and every file with a Kani or loom site is declared in `bounded.toml`; every declared run has a line in `bounded.json` for its current inputs (the model and the configuration, or the listed sources and locked crates, what the run must say, and the pinned tool) that says what it must; a configuration that names no invariant and no property is refused; a document or source cites only models that are declared, and says `planned` of one that is not written. `scripts/test_bounded.py` holds the calibrations on a scratch tree with stand-ins for the tools: an edit of a model fails by the run's name until it is run, a mutant that passes or violates another invariant is a failure that leaves no record, as is a run stopped at its limit or one whose tool is missing. The same check holds each model to the functions it names (#1473): a named function whose tokens changed since its last look fails until `scripts/bounded look` records a reason, and the models that name no code are listed. And it holds each configuration that must pass to what it reached (#1530): an action it never takes, a part of the model that no passing configuration evaluates and an implication whose premise no passing run shows each need a reason in `bounded.toml`, and a reason whose part is reached after all is refused.
- `release-tests` (#366 to #368): `scripts/test_release.py`, the release command's preflight rules, the resume and step table of `scripts/release cut`, a failed lane stopping its sibling's process group and labelled containers (#386), the gates judged only by the build of the gated commit (#367), the claims step's stop at a ship plan of more than 200 mutants with the inputs that moved (#1626), and `publish`'s refusal of a commit whose unit or quality receipt `writfold kb gate status` does not call satisfied, on scratch repositories with a stand-in binary.
- `wf-cases` (#302, with `wf-cases-self-test`): the vocabulary cases under `fixtures/vocabulary-wf/` and `proofs/Calculus/OntologyCases.lean` are the same set, the codes of each Lean case's faults (`fixtures/vocabulary-wf/codes.toml`) are the codes in its `expected.codes`, and the Rust test `vocab_wf_cases` reads the fixtures with the shipped readers and sema passes, so a removed pass fails the step. Tested parity, not a proof about the Rust.

`/evidence/obligations.json` contains named required checks, statuses, an explicit empty skips list, and artifact SHA256 hashes. Standard output, standard error, command arguments, working directories, elapsed time, exit codes, checker reports and exact generated fixture bytes remain available. A missing executable, timeout, malformed output or unmet prerequisite fails a required obligation. The enclosing gate runner binds this evidence to source/tool/lock identities.

The receipt lists freshly generated synthetic fixture roots. Before hashing, the producer makes only those roots and their directories traversable (`0755`) and ordinary fixture files readable (`0644`). Exact source-export controls preserve their file modes so normalization cannot erase a mode-drift counterexample. Fixture symlinks fail closed in this producer; separate Rust tests exercise source-link refusal in disposable directories. No product source permissions, real secret inputs or already-sealed attempts are changed.

## Syntax ownership and budgets

Pinned `syn` parses every Rust file. Token spans, rather than source regexes, identify nonblank, noncomment lines; `//` in a URL/string is not a comment. Rust doc comments do not consume the code-line budget. Nested inline modules, free functions, methods, default trait methods and closures are visited.

Handwritten modules have a 400-line ceiling and a warning above 250. Function/closure bodies have an 80-line ceiling and a warning above 50. `main.rs`, `build.rs` and application orchestration modules have a 250-line ceiling. There are no wildcard size waivers.

`macro_rules!` matchers identify metavariable fragment kinds. Every handwritten expansion template is normalized into parseable representative syntax and inspected once, retaining source spans; unsupported fragments or expansions fail closed. Invocation arguments cannot silently supply uninspected executable declarations. Unknown macros fail closed. The JSON macro has a dedicated recursive grammar adapter that visits embedded Rust expressions, including closures. Supported standard expression macros inspect their expressions; unparsed dangerous arguments are rejected. Derive-generated declarations are restricted to the explicitly classified standard/data/error derives. Parser token DSL macros are an exact development-tool scope, not a production escape hatch.

Nominal compile controls use separate root-package identities and require a
fresh positive consumer artifact. A retained failure exposed Cargo reusing a
successful same-named consumer for a different negative fixture. Cache reuse
cannot count as the required wrong-ID/unit/state rejection; exactly the intended
compiler error and primary source span remain required.

Integration tests, examples and benches are development contexts for the syntax audit, but workspace Clippy policies still apply to all targets. Fallible test setup uses `Result` rather than panic/unwrap waivers. Development contexts are not excluded from size or unsafe checks. `writfold-xtask` is explicitly a tooling crate permitted to inspect JSON metadata and perform IO; its Rust source still receives syntax, budget and error-path inspection.

In `writfold-kb` a file is read through `crates/writfold-kb/src/files.rs`, which takes only a regular file: the standard library's `fs::read`, `fs::read_to_string` and `File::open` are refused in every other module outside tests (rule `plain-read`, [#1568](https://github.com/writfold-dev/writfold/issues/1568)). The rule reads paths as written, so it does not see a read a macro builds or one made through `OpenOptions`.

Git's configuration files have one reader, `crates/writfold-runtime/src/gitconfig.rs` ([#1674](https://github.com/writfold-dev/writfold/issues/1674)). In `writfold-kb` and `writfold-runtime`, outside it, the module that starts Git and tests, `join("config")` and text that starts a `[remote` header are refused (rule `git-config-read`). The rule reads what is written, so it does not see a path built another way.

What a repository's URL names has one owner, `crates/writfold-records/src/repo_url.rs` ([#1673](https://github.com/writfold-dev/writfold/issues/1673)): outside it and tests, taking `.git` off a text with `strip_suffix` or `trim_end_matches` is refused (rule `repo-url-key`).

## Mutants that no stage runs

`writfold-xtask quality` refuses, and names, a kernel mutant of `proofs/mutants.py` that no claim of `proofs/claims.toml` names, since a release runs only those a claim names ([#1378](https://github.com/writfold-dev/writfold/issues/1378)). It also refuses a mutant written outside `MUTANTS` or, for `laws/core_mutants.py`, outside `CORE_MUTANTS`. A kernel mutant that is outside the claims on purpose is listed with its reason in `EXEMPT` (`tools/writfold-xtask/src/claims.rs`); there is none. That `claims.toml` declares each mutant as `mutants.py` has it is the `claims-mutants` check.

## Component boundaries

`writfold-xtask quality` also holds `boundaries.toml` against every workspace crate ([#1389](https://github.com/writfold-dev/writfold/issues/1389)). It runs alone, without Cargo metadata:

```sh
cargo run -q -p writfold-xtask -- boundaries            # [--crate NAME] [--report PATH]
cargo run -q -p writfold-xtask -- boundaries --lower    # after removing references
```

Each crate has a `[crate.NAME]` table. `order` is lowest first; a module may use its own component and every one before it. `writfold-kb` groups its modules in `[crate.writfold-kb.component]`; in the other crates each top-level module is its own component. `crate` stands for the items of `lib.rs` or `main.rs`. A reference is a path written in code that names another top-level module: `use` leaves, full paths, `super::` and `self::`, root re-exports (counted as the module they come from), macro arguments and `macro_rules!` bodies, attribute arguments and `serde`'s path strings. A re-export through another module counts against the defining module too when that is against the order. Code under `cfg(test)`, `cfg(kani)`, `cfg(loom)` or `#[test]` does not count; the `cfg` decides, not the file's name.

The check refuses:

- a reference against the order that `against` does not list, or more of them than listed;
- a row with more references than the code has: lower it with `--lower`, which never raises or adds a row;
- a module no component claims, a claimed module that does not exist, a crate without a table;
- a glob import or a new name for the crate root (`use super::*` at a top-level module, `use crate as x`), which would hide which modules are used;
- a file under `src/` that no `mod` declaration reaches;
- outside test code and `writfold_runtime::git::start`, `Command::new` of a `git` and `.join("git")`: a Git is started, and looked for, in that one place ([#1440](https://github.com/writfold-dev/writfold/issues/1440)). Not seen: either inside a macro's arguments, a name held in a variable or built from pieces, a `git` that a shell or another program starts, and what a dependency starts.

**Adding a module:** name it in one component of its crate, or, where there are no components, in `order` after everything it uses and before everything that uses it. A new crate gets its own table. A row in `against` is not how a new dependency is admitted: move what is needed down, or move the caller up.

It does not see a method or field used on a value whose type is never named, further uses of a name already imported (a `use` counts once, so a listed count does not grow with them), what a glob of another module brings in, a path a macro builds from pieces or that a macro from another module expands, what another crate's macro or `include!` writes, or a re-export hidden in a `type` or `const`. It reads source text and proves nothing about behaviour. The printed totals (edges, references, the largest cycle and its lines) leave out the references of `lib.rs`/`main.rs` themselves and to their items; the counts against the order include the latter.

## Architecture and safety

The [toolchain map](../rfcs/2026-12-13-toolchain-monorepo.md) is checked in `tools/writfold-xtask/src/{rings,graph}.rs`. Members must live under the correct `apps/`, `crates/` or `tools/` path. Each application and Rust tool has one binary named for the package; a library cannot hide another installed command. Local dependencies must point inward and be explicitly allowed. `writfold-dependencies.txt` beside the checker lists the reviewed external package names reachable from `writfold` in the all-feature metadata graph; adding a dependency for another application does not admit it to the KB binary. This is a dependency check, not a network sandbox. Unknown workspace members require classification. Renamed, optional, build, dev and target dependencies are checked by Cargo package identity, not import spelling. Resolved edges are traversed from every workspace member. Product crates cannot depend on tooling. The domain crate uses an exact admitted pure closure; a newly introduced external dependency requires classification rather than slipping past an IO-name denylist. OpenSSL/native-tls packages are rejected in the active graph and in direct declarations.

Pure production crates cannot import ambient filesystem/network/process/environment/clock/thread/IO APIs or emit stdio through macros. Aliased/grouped imports are inspected. Domain `Deserialize` derives, implementations and imports are rejected: untrusted bytes must enter through checked wire conversions. Untyped `serde_json::Value` is rejected in the domain and app crates. Unsafe blocks/functions/traits/implementations/foreign boundaries and unsafe attributes fail; broad unsafe/panic lint allowances fail. Production panic, unwrap, expect, todo and unimplemented paths fail. No invariant exception is currently admitted.

## Direct checker interface

After producing full Cargo metadata and building the tool:

```sh
cargo run -p writfold-xtask --locked --offline -- quality \
  --root /work/writfold \
  --metadata /evidence/workspace-metadata.stdout \
  --report /evidence/manual-quality.report.json
```

A completed report has `schema: 1`, `complete: true`, an explicit `success` boolean and structured diagnostics. A successful shell exit without a completed report does not qualify the source.

## Scope and evidence status

These checks enforce syntax/typing/dependency boundaries, not semantic correctness or formal refinement. They do not replace the Aeneas proofs, the TLC models, unit tests or runtime integration. Advisory/license qualification with a retained advisory snapshot is not implemented by this producer and must not be inferred from its success. Executed status comes from retained gate attempts, not from the existence of this document.
