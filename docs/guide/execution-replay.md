# Why did this step advance, and does its evidence still count?

Read the [plan](run-graph.md) from the subject checkout, with `WRITFOLD_KB`
pointing at the KB clone and `run` set to the recorded run ID. No local
current-run pointer is needed. Rebuilding writes a local index, not a new
history. None of these commands runs a gate:

```sh
writfold kb index rebuild --json
writfold kb plan status --gates --run "$run" --json
writfold kb gate status --run "$run" --json
writfold kb resume "$run" --packet --json
```

## Then: follow the files, not today's gate row

In the [fixture](../../apps/writfold/tests/kb_execution_replay.py), start at
`runs/<run>/` in the KB:

1. `plan/splice-change.1.json` names the saved `plan/templates/<digest>.toml`.
   Its steps are `design: design premise=TASK-1` and `implement: unit`.
   `policy/pin-*.json` covers that splice and pins both gate definitions.
2. `plan/done-change.1~design.json` records `change#1/design`. `premises`
   gives the ticket's path and Git blob. `met` says `design` was `satisfied`
   and names its evidence, definition digest and content digest.
3. Follow `met[].evidence` to `gates/design-*.json`. The [receipt](gates.md)
   reports `pass`, exit 0. Its `subject.commit` names the service revision;
   `subject.scope` matches `met[].content`. The definition digest matches
   both `met` and the pin. Read `.writfold/gates/{design,unit}.toml` in
   that service revision: both accept only `satisfied` and check `src/**`.

## Today: compare the readings

In all five cases `design` stays **done**, the plan is **incomplete** and
`change#1/implement` still owes `unit` (open). `gate status` exits 2 even
in the unchanged case. `plan status` exits 2 on the stale cases, otherwise
0. A complete packet describes coverage, not readiness.

| Only change | Design gate now | Done step | Packet |
|---|---|---|---|
| None | satisfied | no stale flag | complete |
| Edit `TASK-1` | satisfied | stale; premise shows recorded and current blobs | complete |
| Edit `src/app.txt` | stale; names the changed path | stale; premise held | complete |
| Try `gate waive unit` | satisfied | unchanged; waiver refused (3), nothing filed | complete |
| Break the receipt's JSON | open, plus an invalid filing | stale | partial |

The premise belongs to the step, not the checker. A stale step does not
rewind the cursor; [guarding with `plan.fresh`](hooks.md#guard-rules) is a
separate choice. With malformed evidence the rebuild and packet exit 2.
The done event still reports what counted then, but you cannot verify the
outcome from that damaged file. `open` is neither an observed failure nor
an explicit historical `unknown`. A later receipt can decide today's gate;
compare paths before attributing its result to the earlier step. There is
no combined then/now view.

## Reproduce the comparison

From the Writfold source root, with Python 3, Git and a build including
[#420](https://github.com/writfold-dev/writfold/issues/420) (dev.76 or later):

```sh
python3 -I apps/writfold/tests/kb_execution_replay.py /path/to/writfold
```

The fixture runs `design` once during setup. Each case uses two independent
clean clone pairs at matching commits. It compares rebuilt readings and
obligations, requires `--run` in the next command even when both clones
agree, checks worktree files and counts checker calls outside the repositories. This exercises one binary and no age rules. It does not test
clock boundaries, policy drift, later receipts, loop rounds or replanning,
or say that executing the checker again would give the same result.
