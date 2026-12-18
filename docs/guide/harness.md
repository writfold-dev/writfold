# The harness: Core's policy at every site

> **Status:** a development preview. Built on `main` after v0.6.0-dev.80 (#483, #468): `writfold-agent --script` drives a scripted model (no provider) through Core's policy at pre-tool, post-tool and stop, with two tools, `read` and `kb`. Planned: a model provider (#454), `edit` and `run` (#455, #456), skills at session start (#466), the stop site's drafts (#467), subagents and mail (#478). Design: [direction RFC](../rfcs/2026-12-18-harness-direction.md).

Under Claude Code, Writfold's hooks are a guard: they judge the calls Claude Code shows them. In the harness every call goes through a site the engine cannot skip, and Core answers it in process under a closed posture: an undecided site never passes.

## A scripted session

```sh
writfold-agent --kb KB --run RUN --script review.json
```

The script is one model response per entry of `turns`:

```json
{"prompt": "Check the config default against the guidelines.",
 "turns": [[{"call": {"tool": "read", "kind": "read", "subject": "src/config.rs", "args": "L1-L2"}}],
           [{"call": {"tool": "kb", "kind": "kb", "subject": "find config"}}],
           ["done"]]}
```

The exit code says how the turn ended: 0 settled, 3 a stop still owed something when its bound was spent, 4 a result was withheld or the prompt declined, 1 otherwise. Every released result has one line in the session ledger (`<KB git dir>/writfold/sessions/<session>.jsonl`, `via: harness:writfold-agent`), written before the model sees the result.

## The trailer

Every result ends with one line the host writes after the tool returned:

```
# coverage=complete|partial left=N|unknown source=SOURCE record=RECORD
```

| Field | Means |
|---|---|
| `coverage=complete` | the result is the whole subject: every line of the file (`read`), or Core's own `coverage=complete` (`kb`) |
| `coverage=partial left=N` | a part of the file; `N` lines were left out. A range never claims the whole file |
| `coverage=unknown` | the result is not exactly the selected bytes (a file that is not UTF-8), Core's answer was partial or missing required information (exit 2), or the call failed |
| `source=` | `path@COMMIT#La-Lb` for a read of a clean file, `path@worktree#La-Lb` when the file differs from the commit; `kb:VERB` for a `kb` call; `none` |
| `record=` | the ledger line written for the call (`ledger:SESSION#N`); a tool cannot supply it |

What `read` may claim is the proved `native::receipt::cover` over the proved byte `extent`. A read whose coverage is unknown, or that failed, is recorded as a plain tool call and never meets a `saw:` requirement (`native::receipt::saw`).

## A refusal

A refused call shows Core's reason, which names the rule, its file and what is owed, then one `next:` step:

```
✗ refused at pre-tool: writfold guard rule guidelines-first (enforced at the harness site): read the
  Rust guidelines before the code; …; owes: the harness has not reported a read of docs/rust.md …
  (rule: .writfold/guards/guidelines-first.toml)
  next: read docs/rust.md through the harness's read tool
```

The same refusal of something owed is shown twice, then put to the operator as a question; a rule's own deny (`require = ["never"]`, a delivery denial) is never put to the operator. A change to any file under `.writfold/` during the session refuses every call and names the file.
