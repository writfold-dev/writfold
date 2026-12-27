# Cleanup inventory, 1 December 2026

> **Frozen history (18 December 2026, [#497](https://github.com/writfold-dev/writfold/issues/497)).** This is the cleanup audit of 1 December 2026. Its text stays as the record; it is no longer updated. The current design is [design.md](design.md).

> **Status:** the audit of [#125](https://github.com/writfold-dev/writfold/issues/125), taken after #190 (default literals) and #184 (`WRITFOLD_HOOK_DEADLINE_MS`). One row per thing found; the decision says why something current needs it (keep) or why nothing does (remove). No record reading is changed by this pass.

## Command aliases and hidden surfaces

| Path | What reads it | Decision |
|---|---|---|
| `crates/writfold-app/src/kb/cli.rs` (clap `alias`, `visible_alias`) | none exist: grep finds no alias and no hidden subcommand | nothing to remove |
| `cli.rs` `--at COMMIT` (hidden flag) | `common` refuses it with a message | keep: the refusal is the answer to a flag a user may type (RFC `2026-11-20-links-from-trailers-and-at-commit`); the message now says "not built yet" instead of naming a milestone |
| `cli.rs` `.hide(...)` on flags a verb does not take | per-verb help | keep: it only trims each verb's help |

## Environment variables read by the product

| Variable | Read in | Decision |
|---|---|---|
| `WRITFOLD_KB`, `WRITFOLD_GIT`, `WRITFOLD_SESSION` | `workspace.rs`, `seat.rs`, `app/kb/proposals.rs` | keep: in `kb --help` and the guides |
| `WRITFOLD_KB_REPOS`, `WRITFOLD_KB_WORK`, `WRITFOLD_KB_VERIFY` | `store/`, `verbs/impact.rs`, `index/mod.rs` | keep: named in guides and in the messages they cause |
| `WRITFOLD_HOOK_DEADLINE_MS` | `hook/site.rs` | keep: current (#184) |
| `WRITFOLD_CHECKER_TIMEOUT` | `stale/checker/spawn.rs` | keep: documented in the guides |
| `WRITFOLD_VALE` | `deliver/vale.rs` | keep: documented (vale for documents) |
| `WRITFOLD_THEME` | `crates/writfold/src/main.rs`, `writfold-tui` | keep: documented in `watch.md` |
| `WRITFOLD_GATE`, `_GATE_DIR`, `_GATE_ARTIFACTS`, `_CANDIDATE` | set by `gate/exec.rs` for a gate's command, not read | keep: the contract with gate commands |
| `WRITFOLD_PROJECT`, `_PROTECTED`, `_RECEIVER_KB` | the receiver recipes under `docs/guide/recipes/` | keep: documented in `receiver.md` |
| `WRITFOLD_HARNESS` | `plugins/writfold/adapter/claude_code.py` | keep: the adapter's |
| `WRITFOLD_KB_WHY_SECTIONS` | `app/kb/verbs.rs` (a comma-separated override of the sections `why` takes its rationale from) | **remove**: no guide, help line or test names it, only the v1 design note; the default list is what every answer uses. The library parameter (`Verb::Why { sections }`) stays for embedders and tests |
| `WRITFOLD_WEFT` | not read since Weft's removal (#54); `changes.md` says it is ignored | already gone |
| `WRITFOLD_KB_BLESS`, `_KB_TIMING`, `_KB_*_FAULT_*`, `_KB_*_CHILD`, `_KB_PARITY_DIR`, `_KB_KILL_ROUNDS`, `_REQUIRE_VALE`, `_PROCESS_TEST_*`, `_FS_RELATIVE_ROOT`, `_TEST_JOBS`, `_VALE_PLANTED` | tests only | keep: test controls, not the product |
| `WRITFOLD_BUILD_*`, `_ATTEMPT`, `_TOOL_IMAGE`, `_CI_*`, `_DEFAULT_*` | `compose.yaml`, `scripts/` | keep: build and gate tooling, not the binary |
| `HOME`, `PATH`, `XDG_CONFIG_HOME`, `NO_COLOR`, `TERM`, `COLORTERM` | config lookup, program search, colour | keep: standard |

## Old field fallbacks in readers

| Reading | Where | Decision |
|---|---|---|
| gate receipt without `seq` is `[invalid]` | `gate/receipt.rs` (`seq is missing or not a count`) | stays: this release cannot order such a receipt, and reading it as 0 could let it tie or outrank a real filing; `gate set-aside` (#240) is the way to move one aside |
| gate statement without `seq` reads as 0 | `gate/statement.rs` | stays: reads first in file-name order, as before `seq` existed; changing it would change what existing attestations and waivers mean. Proposed for a later RFC only if #240 shows the invalid reading is wanted here |
| delivery check receipt and manifest without `seq` read as 0 | `deliver/receipt.rs` | stays: same reason; v0.6.0-dev.4 receipts exist in KBs |
| candidate without `step` is judged against the run's current step | `deliver/`, `invocation.bound` | stays: that was the earlier rule; an invalid reading would unmeet gates of runs already closed |
| generated cover row without unit digests is judged by the earlier rule (stale when any member moves) | `gate/checklist/unit.rs` | stays: the row cannot say more, and `stale` is the safe side |
| decision without `accepted_revision` | nothing reads the field | stays: nothing to change |
| unversioned `TAG.OFFSET` cursor | `cursor.rs` (`UnsupportedVersion`) | stays: a cheap, tested refusal with a clear message |

## Cargo features and dependencies

| Item | Decision |
|---|---|
| feature `capture-world` (`writfold-tui`) | keep: gates `capture_world` in `tests/kb_frames.rs`, the website capture |
| every other crate declares no features | nothing to remove |
| dependencies of each crate (each name searched for in that crate's Rust sources, tests and examples) | none unused |

## Strings

| Item | Decision |
|---|---|
| `tuft-cursor/2` in `writfold-records/src/cursor.rs` | renamed `writfold-cursor/1` (declared out in `proofs/laws.toml`: a hash domain, not a stored schema). A cursor from an older binary parses and reads as `Tampered` ("cursor check failed"), tested; cursors are short-lived and re-running the verb issues a new one |
| "M4" in `cli.rs`, `verbs/status.rs`, `verbs/timeline.rs` | reworded to "not built yet", "not read yet", "not listed yet" |
| mentions of the Tuft adapter in `write/cite.rs` and `write/span.rs` comments | left: history comments, not read; reword when those files are next changed |
