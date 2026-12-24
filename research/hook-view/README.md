# Spike: a guard hook that takes no write lock (#1285)

Throwaway code on the branch `research/architecture`. It is not built by the
workspace and is never merged. The design and the numbers are in the comment
on #1285.

| File | What it is |
|---|---|
| `refresh-timing.patch` | A switch in `index/refresh.rs` (`ZZ_LENS=hash` or `parse`): the refresh works out the changed files, hashes them, with `parse` derives them in memory, stores nothing and takes no lock. It measures what the hook's own work costs. It still answers from the stored row, so its answers are not the view's. |
| `view_spike.py INDEX.sqlite` | The view itself, on a stored index opened read-only: TEMP views `claims` and `records` in front of the stored tables, three cases, the query plan. Without project synthesis. |
| `hook_after_edit.sh` | The hook 15 times, each after an append to one file. Needs `WRITFOLD` (the patched binary) and `EVENT` (a PreToolUse event as JSON). |
| `mix.py` | Writers that append to large files and run `kb brief`, beside hook loops; the hooks' latency distribution. Needs `WRITFOLD`, `KB`, `EVENT`. |

Build the patched binary into a directory of its own:

    git apply research/hook-view/refresh-timing.patch
    CARGO_INCREMENTAL=0 nice cargo build --release -j4 -p writfold --target-dir target/research/lens
    git checkout crates/writfold-kb/src/index/refresh.rs
