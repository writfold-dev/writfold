# Contributing

The rules and who decides are in [GOVERNANCE.md](GOVERNANCE.md). This page is
the how-to.

## Start in the right place

| I want to… | Go to |
|---|---|
| Report something that is broken or wrong, or a regression | a [bug report](../../issues/new?template=bug_report.yml) |
| Propose a new capability or a change in behaviour | a [feature or design proposal](../../issues/new?template=feature_request.yml) |
| Implement something | a pull request that links an `accepted` issue or an accepted [RFC](docs/rfcs/README.md) |

Issues are the only intake channel. New issues get `needs-triage`. The owner
accepts them, labels them `needs-rfc` when the design must be written down
first ([when an RFC is required](docs/rfcs/README.md#when-an-rfc-is-required)),
and puts them in a milestone.

A trivial fix can go straight to a pull request without an issue: a typo, a
doc correction, a dependency bump, or an obvious one-line fix with no change
in behaviour. If you cannot tell whether it is trivial, it is not. Open the
issue.

## Repository map

One Cargo workspace, separate binaries. See the [toolchain RFC](docs/rfcs/2026-12-13-toolchain-monorepo.md)
for the dependency rules, proof obligations and how to add an application.

- `apps/writfold/`: standalone Core (`kb`) and its integration tests.
- `apps/writfold-agent/`: development console over the same KB library, plus
  PTY and terminal cell tests. It is not in the Core installer.
- `crates/writfold-fetch/`: the one fetch path (allowlist, robots.txt, caps, judged redirects, snapshot store) that the crawler and the agent's `web` tool share (#677).
- `apps/writfold-crawl/`: the crawler (seeds, allowlist, robots.txt, size and time caps, `--world`,
  `--offline`, store writes, `report.json`); it shares the snapshot format,
  citations and decisions with the KB and never reads one. It is, with the agent, the only application that links an HTTP client.
- `tools/`: `writfold-xtask` (source and dependency checks).
- `crates/`: `writfold-app`
  (argument handling), `writfold-kb` (runs, gates, plans,
  deliveries, hooks), `writfold-index` (workspace, pin, derived SQLite index
  and atomic write protocol), `writfold-records` (a path's kind, one file's
  facts and the resume cursor, with no IO), `writfold-core` (the pure decision functions),
  `writfold-runtime` (Git, file and process effects), `writfold-domain` (shared checked values), `writfold-sources`
  (citation, front matter and Markdown codecs). `writfold-harness` and
  `writfold-harness-view` are the [harness](docs/rfcs/2026-12-18-harness-machinery.md)
  scaffold: a pure engine and a pure presentation model. Core never
  depends on them.
- `proofs/`: the Lean proofs over `writfold-core`
  ([how](docs/writfold/aeneas.md)). `spec/`: the TLA+ models.
- `docs/guide/`: the guides. `docs/writfold/`: the
  [mission](docs/writfold/mission.md) and the
  [design](docs/writfold/kb-v1-design.md). `docs/rfcs/`: the
  [RFCs](docs/rfcs/README.md), one per design decision, built or planned.
  `docs/design/`: the [harness design reference](docs/design/README.md) (screens, design
  language, palette). A change to the harness's UI checks it first and updates it.
- `plugins/` and `.claude-plugin/`: the Claude Code plugin and its
  marketplace entry.
- `fixtures/`: test knowledge bases and guard conformance cases.
- `scripts/`, `compose.yaml`, `docker/`, `qualification/`: the
  [quality and unit gates](docs/writfold/quality-gate.md).

`cargo test --workspace` runs the tests.

## Building and checking

Read [AGENTS.md](AGENTS.md) first. Check the change and say what you ran.
A routine push to `main` requires no local proofs run, quality or unit
runs, or commit-message receipts.
A push is not evidence that a gate passed. Proofs before wiring and release
qualification are separate requirements.

### Where a build goes, and its size

- **On your machine** (`cargo build`, `cargo test`): the checkout's own
  `target/`, which goes when the checkout goes. It reaches tens of GB, mostly
  debug information and incremental state. To keep it small:
  `export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0`.
- **Gates**: a Docker volume for each checkout, with those three set
  ([quality gate](docs/writfold/quality-gate.md)).
- **Release build**: `~/.cache/writfold-release/target`.

### Checks you can run from a fresh clone

With the toolchain that `rust-toolchain.toml` pins (Rust 1.98.0) and
Python 3.11 or newer; the first two were exercised from a fresh clone on 21
November 2026:

```sh
export RUSTUP_TOOLCHAIN=1.98.0   # the quality script also builds crates outside the checkout
CARGO_TARGET_DIR=$PWD/target python3 scripts/writfold_quality.py --evidence /tmp/writfold-quality
cargo test --workspace --locked
```

For changes to `crates/writfold-core` or `proofs/`, you can run the proofs
gate with Docker. It needs no private material, and a full run with mutant
calibration takes hours:

```sh
docker compose -f compose.proofs.yaml run --build --rm proofs
```

The first runs rustfmt, clippy (`-D warnings`), the size budgets and the
architecture checks of `tools/writfold-xtask`, with their calibrations;
it exits 0 only when every check passes and writes its findings under
`--evidence`. The proofs gate regenerates the Lean translation, refuses
drift, builds the proofs, audits their axioms and calibrates the mutants.
New or changed decision logic must be proved in Lean and pass the proofs
gate **before** it is wired into a verb
([aeneas.md](docs/writfold/aeneas.md)). No `unwrap` or `expect`.

### Release gates (owner, on main)

Releases require a current proof record and satisfied quality and unit
receipts. The owner can also [run these gates](docs/writfold/quality-gate.md)
voluntarily from `main`. The wrappers use an admitted tool image
(`scripts/gate bootstrap`), the operator's storage and a pinned private
playbook, so they cannot be run from a public clone. A pull request's checks
above do not replace them, and they do not replace review. This repository
has no public CI at present.

A gate and `scripts/release claims` say how much room is free before they start
anything long, and refuse below the floors of the operator's storage binding
with a `next:` step.

### Cutting a pre-release (owner)

The order comes from
[the release-speed RFC](docs/rfcs/2026-11-22-release-speed.md) (decision 4
as amended for [#367](https://github.com/writfold-dev/writfold/issues/367)).
One command runs it from `main`, resumably:

```sh
scripts/release cut 0.6.0-dev.N --dry-run   # what each step would do, and which are done already
scripts/release cut 0.6.0-dev.N             # add --no-push to stop before the tag and the push
scripts/release status                      # the step table: start, end, seconds, outcome, log
```

A release has two binaries, `writfold` and `writfold-crawl`, built together by `scripts/release build` (static musl, a `.sha256` each, both uploaded and both downloads verified by `publish`).

`cut` runs `preflight` (every cheap refusal: clean tree on `main`, release
notes, the milestone's open issues each closed by a commit about to be
pushed, `gh` auth, rustfmt, mutant sites, spent amends, the laws page,
claims coverage, the pinned `cargo-tauten`, `tauten-check` (with a stale
record, any error a claims run cannot clear still refuses), that each kernel
function's claim subsumes its arithmetic and indexing findings, no `#[ignore]`,
the xtask report, the admitted tools image and registry volume, the
storage floors, the site checkout and a python with PIL), then `prepare`
and the release commit; then, side by side, `claims` (in a detached
worktree, since the gates bind the checkout) and the release build
followed by the unit gate, run by that build (its scope leaves
`proofs/claims.json` out); then `timing`, the claims commit, the laws page,
rustfmt, `tauten-check`, the quality gate on the claims commit, the KB
commit, the gates commit, `publish`, `git push origin main` (never forced),
`site` and `close`. A failed step stops it with its log; running it again
skips every step whose result is already there. The host `cargo test` and
the host release build are not part of a release: the unit gate is the test
run of record, and the release build runs the gates.

The single steps stay callable:

```sh
scripts/release preflight [VERSION]     # read-only; one line per check, exits 1 naming the failures
scripts/release prepare 0.6.0-dev.N     # Cargo.toml, Cargo.lock, README; then commit
scripts/release claims                   # preflight, then ship-level claims (a stable tag: --full)
scripts/release build HEAD               # musl binary, .sha256, smoke test
writfold kb gate run unit                # from main, beside claims
# commit proofs/claims.json; then from main:
writfold kb gate run quality
scripts/release publish COMMIT           # refuses a commit `writfold kb gate status` does not call gated
scripts/release site                     # installer pins, og-image (re-runs with a python that has PIL), deploy, verify live
scripts/release close                    # closes the milestone once nothing in it is open
```

## Commits

- Name the issue: `Refs #N` while work is under way or ungated, `Closes #N`
  on the commit that finishes it. Close only when the work is on `main`
  and gated.
- If a setup could notice the change, say so in the release notes and update
  the guide page it touches, in the same commit. [changes.md](docs/guide/changes.md)
  is frozen history; do not add lines to it.
- If the work belongs to an RFC, update its `implementation` field and its
  registry row.
