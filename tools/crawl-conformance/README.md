# Offline case runner (provisional)

Read [Writfold's implementer response](implementer-response.md) for proposed
answers to [#410](https://github.com/writfold-dev/writfold/issues/410) and the
[handoff and fixture gaps](implementer-response.md#handoff-and-order-of-work)
for [#411](https://github.com/writfold-dev/writfold/issues/411). These are not
agreed rules. There is no shared standard, licensed case set or crawler here.
The layout below is local to the runner; nothing in this directory establishes
`crawl/1` conformance.

From this directory, using Python 3.10+ on Linux (standard library only):

```sh
python3 -m unittest -v test_run.py
python3 run.py --impl /path/to/executable --fixtures /path/to/cases
```

The first command builds synthetic cases and throwaway programs in temporary
directories. It also checks [original span examples](span-vectors.json) with
Python's `strip` and SHA-256 against fixed normalized text and digest prefixes.
The [Rust codec test](../../crates/writfold-sources/tests/crawl_spans.rs)
reads the same examples (`cargo test -p writfold-sources --test crawl_spans`).
Both exercise already split lines, not byte decoding or crawler fixtures.
Don't point `--fixtures` at this directory.

The second command needs your own **trusted** executable and inputs.
`--impl` is a path relative to the caller or absolute, not a shell command.

## Provisional layout

Point `--fixtures` at a nonempty directory containing only case directories.
Every entry is checked, in name order. Keep any suite metadata outside it.

```text
cases/<name>/
  config.toml
  world.json
  store.before/       optional initial store files
  expected/
    exit.txt          1–3 ASCII decimal digits (0–255), optional final LF
    out/              full expected output tree, including the report
    store/            full final store, including retained files
```

An absent store tree means **empty**, never “skip comparison”. `expected/out`
must contain at least one nonempty file. Exit-only cases aren't supported.
Unknown entries at the case or `expected` level, symbolic links and special
files are errors. The runner loads regular files into memory, so use small
cases. It compares relative file paths and raw bytes recursively, including
hidden files. It ignores empty directories, permissions and timestamps.

## Execution and limits

Each case gets a fresh temporary working directory with copies of the config,
world and initial store files, and an empty `out/`. The runner invokes:

```text
<impl> run --config config.toml --world world.json --store store --out out
```

It checks the exact process exit and both file trees, discards standard
streams and removes the working directory. Failures on stderr name the case;
launch errors, timeouts (`--timeout` in seconds, default 30) and malformed
cases don't stop later cases. Runner exit 0 means all supplied cases matched,
1 means case failures, and 2 means bad arguments or an unusable or empty suite.

The runner makes no network requests. The implementation must honor `--world`
for offline inputs and a fixed clock. A temporary directory **isn't a sandbox**:
the program inherits the environment and host access, and the timeout covers
only the direct child. Use external isolation if network denial is required.
The runner doesn't interpret config, world, reports or exit meanings, verify
suite provenance or coverage, or drive multi-step runs.
