# Seeing a run: `kb export`

Writfold has no viewer of its own. When you want to see a run, `writfold kb export` hands an agent (or a script) one JSON document, and the agent renders it in whatever form you ask for: a table, a summary, a page.

```sh
writfold kb export [--run ID] [--project P] [--repo DIR] [--kb DIR]
```

The document has schema `writfold-export/2`:

```json
{
  "schema": "writfold-export/2",
  "selected": {"run": "run-20261101T090000Z-a1b2c3", "project": null},
  "parts": [
    {"name": "runs", "verb": ["runs", "--plan"], "exit": 0, "answer": {…}, "refusal": null},
    {"name": "gates", "verb": ["gate", "status", "--run", "run-…"], "exit": 3, "answer": null, "refusal": "…"},
    …
  ]
}
```

- `parts` are, in order: `runs` (`runs --plan`), `plan` (`plan status --gates`), `gates` (`gate status`), `timeline`, `resume`, `guards` (`guard status`), `stale` (`stale --cached`, never starting a checker) and `brief`.
- Each `answer` is exactly what `writfold kb <verb> --json` prints, byte for byte; its [envelope](json.md) carries its own coverage, `kb` pin and trailer. `exit` is that verb's exit code.
- A part that was refused keeps its place: `answer` is `null` and `refusal` holds what the verb said. Nothing is left out.
- The run is `--run`, else the current run, else the first run `runs` lists. With none, the run parts say so and the others are still there.
- The exit code is the worst part's, in the order `kb check` uses: 1, then 3, then 2, then 0.
- It is read-only and JSON only. There is no polling mode: run it again for a fresh picture.

An agent asked "show me where this run stands" can run it and answer from the parts, citing each part's own trailer:

```text
$ writfold kb export --run "$run" > /tmp/run.json
Run run-…: plan step `fix` open, gate `unit` satisfied at 4f2a91c,
gate `quality` owed (exit 2 in the gates part), 2 citations stale (stale part).
```
