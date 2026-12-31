# The harness: Core's policy at every site

> **Status:** a development preview that you can work with: a model from the provider you sign in to, tools to read, edit and run commands in a sandbox, subagents and mail. Formats and commands may still change; [what changed](changes.md) lists it by version. Design: [direction RFC](../rfcs/2026-12-18-harness-direction.md); what it looks like: the [design reference](../design/README.md).

Under Claude Code, Writfold's hooks are a guard: they judge the calls Claude Code shows them. In the harness every call goes through a site the engine cannot skip, and Core answers it in process under a closed posture: an undecided site never passes.

## Starting it

Install it ([install](install.md)), type `writfold`, then `/login` in the session. `writfold` starts the harness, `writfold-agent`, found next to itself or on `PATH`. It passes on a line with no words, `login`, `logout`, `status`, `sessions`, and one whose first word begins with `--` (other than `--help` and `--version`); `writfold help session` shows the session's options, and every other word, `kb` among them, is Core's. Without the harness, `writfold` says that this is Core alone and how to add it. The session opens even with no key, so `/login` works there, and its first rows say `not signed in · /login`.

`/login` opens a screen of its own that lists the providers, one row each, with how each stands: OpenAI, Kimi Code and Z.ai (GLM). `/login PROVIDER` opens on that provider's row, and `/logout PROVIDER` asks its sign-out confirmation directly. Arrows and Enter, a digit or a click choose; Esc goes back, and leaving changes nothing. Their ways in:

- **OpenAI — Continue with ChatGPT** uses your ChatGPT plan; no API key is needed. It opens your browser where it can, and shows the link whole; `1` copies it. In a browser on this machine the short link under it works too. If the browser is on another machine, choose *Paste the address* and paste the address it ends on. See and limit what Writfold may use at [chatgpt.com/settings/usage](https://chatgpt.com/settings/usage).
- **OpenAI — Paste an API key** takes a pay-as-you-go key (`OPENAI_API_KEY`).
- **Kimi Code** takes a pasted key from the Kimi Code Console (`https://www.kimi.ai/code/console`, or `KIMI_API_KEY`). You choose the place first — `https://api.kimi.ai/coding/v1` (outside China) or `https://api.kimi.com/coding/v1` (China) — and the key is sent only to the chosen host. Every request identifies itself as `writfold/<version>` and sends no header of another client.
- **Z.ai (GLM)** offers two non-interchangeable keys (`ZAI_API_KEY`): **API key (pay as you go)** at `https://api.z.ai/api/paas/v4` (first, no notice) and **GLM Coding Plan** at `https://api.z.ai/api/coding/paas/v4`. Z.ai's usage policy (`https://docs.z.ai/devpack/usage-policy`) restricts the Coding Plan to officially supported tools — Writfold is not listed, and use in other tools may restrict plan benefits — so choosing the plan key shows that notice starting on *Not now* before accepting a key (from a shell, `writfold login zai --method plan` prints the notice and requires `--i-have-read-the-plan-rule`). Writfold never names itself as a listed tool.

Either way the provider is then asked for its list of models, which spends nothing, and shows what is left of each window when the provider states it. A key it refuses (401) is not stored. A 403, or a 401 that says a permission is missing, is shown in the provider's words and asks whether to keep the key unchecked, starting on No: a restricted key may make responses and not list models. If there is no answer within 10 s the key is stored and marked *not checked*. `x` on a row signs out of that provider only. An environment variable (`OPENAI_API_KEY`, `KIMI_API_KEY`, `ZAI_API_KEY`) wins over a stored sign-in, and only the environment can remove it.

If an agent needs your answer while the screen is open, the screen gives way to the box. While a sign-in is under way it stays and says who waits, until that step ends or you press Esc. Nothing you typed for the screen answers the box: what arrives before the box takes keys is dropped. The box takes keys after a second with no key, and a key held down stops counting after five seconds. Esc and Ctrl+C always work.

`/status` says which sign-in is in use, and `/logout [provider]` signs out. `writfold login [provider] [--method plan|key] [--api-key-stdin]`, `writfold status [provider]` (one line per provider when omitted) and `writfold logout <provider>` do the same from a shell (a key is never passed as an argument); `writfold logout --forget` also forgets this machine's registration, which a change of ChatGPT account needs. If your plan does not offer the default model, the error lists those it does: start with `--model-id NAME`.

`writfold` with no options opens the interactive session on a KB and a run it chooses, and says so in one dim line before the session starts (`KB ... (~/kb), run run-... (current)`).

- **KB**: `--kb DIR`, then `$WRITFOLD_KB`, then the project's `.writfold/kb.toml`, then the nearest KB above the working directory, then `~/kb` (`kb = "path"` in the setting, relative to the Git top-level of the working directory, absolute, or starting with `~/`). This is the order of every `writfold` command ([KB layout](kb-layout.md)). A missing `~/kb` is created on first start (`git init`, then Core's own `kb init`). A named path is never created: if it is not a KB the start is refused and says so. A command the session runs has `$WRITFOLD_KB` set to this KB.
- **Run**: `--run ID`, else the open run Core marks current here (`writfold kb runs --open` shows it as `!current`), else the only open run, else a new run (project: the Git directory's name, task "Harness session"). With several open runs and none current it lists them and exits 2: pick one with `--run`.
- **Model**: `openai` unless `--demo`, `--script` or `--once` is given.
- **Width**: the terminal's, read at start and on resize; without a terminal (`--once`, pipes) 80 columns.

## Installing it, and which Core formats it reads

The regular install brings both: `writfold`, the command you type, and `writfold-agent`, the file it starts; `--core` installs `writfold` alone ([install](install.md)). The harness is the third asset of each release, `writfold-agent-x86_64-linux-musl` with its `.sha256`, built static from the same commit as Core and the crawler, and it carries the release's version ([install](install.md#the-harness)). It links the same `writfold-kb` crate as `writfold`, so it reads exactly the formats of the Core of its own release, and nothing else:

| Format | Read by the harness for |
|---|---|
| `writfold-agent-profile/2` | spawn by profile (#531) |
| `writfold-guard-rule/1`, `writfold-guard-site/1`, `writfold-guard/1` | the policy at every site |
| `writfold-harness/1` | the binding of a host's tool names |
| `writfold-policy-pin/1` | the pinned policy |
| `writfold-plan-event/1`, `writfold-plan-event/2`, `writfold-plan-revision/1` | the plan and checkpoints |
| `writfold-gate/1`, `writfold-gate-receipt/1` | gates and their receipts |

A file in a format outside its row is not half-read. Core's parser refuses it with its own message, and a profile in an unsupported format is not declared (a test pins this); the session starts no turn on a policy that does not parse. A harness and a Core of different releases are not a supported pair: install both from one release.

## A scripted session

```sh
writfold --kb KB --run RUN --script review.json
```

The script is one model response per entry of `turns`:

```json
{"prompt": "Check the config default against the guidelines.",
 "turns": [[{"call": {"tool": "read", "kind": "read", "subject": "src/config.rs", "args": "L1-L2"}}],
           [{"call": {"tool": "kb", "kind": "kb", "subject": "find config"}}],
           ["done"]]}
```

The last line is the main agent's status. The exit code says how the turn ended: 0 settled, 3 a stop still owed something when its bound was spent, 4 a result was withheld or the prompt declined, 1 otherwise. A session that `SIGTERM`, `SIGINT` or `SIGHUP` ends, at a terminal or with none, ends in order ([#1545](https://github.com/writfold-dev/writfold/issues/1545)): what runs is stopped, the attempt of a gate that ran is closed with the receipt of the stopped run, the journal ends the session, and the process then dies of the signal, as it would have with nothing to end: a shell shows 143, 130 or 129, a loop in bash stops at ctrl+c, and a caller that asks sees the signal. That end may take 5 seconds; after them, or at a second `SIGTERM` or `SIGINT` more than half a second after the first, the process dies of the signal at once. A signal that was ignored when the process began stays ignored: under `nohup` a hangup ends nothing, and neither does an interrupt in a job a script started with `&`. While your editor holds the terminal, an interrupt is the editor's. `SIGKILL` and a crash give no time: the attempt of a gate that ran stays open, and the next resume says so. Every released result has one line in the session ledger (`<KB git dir>/writfold/sessions/<session>.jsonl`, `via: harness:writfold-agent`), written before the model sees the result.

## Session start and skills

In a repository, a session does not take a run of another project: it starts its own and says which run it passed over ([hooks](hooks.md#the-shared-pointer-and-a-kb-with-several-projects)). At session start in full screen, the chosen KB and run line is drawn inside the opening block rather than before full screen takes over. The `session-start` summary shows at most three word-wrapped rows of the last checkpoint note (with its age and `HEAD has moved since` when `HEAD` has moved), followed by `… N more rows · /kb to read it` while the model and `Ctrl+O` still receive the full note; a brand-new run with only its opening checkpoint shows one row (`a new run: say what you want done; it is recorded as you go`) instead of `run: Harness session` and `last note:`. When no KB is present, the opening block says nothing is recorded and names `writfold kb init ~/kb`. Where no asset names the repository, the start receipt names that omission (`3/3 records · no asset names this repository`) instead of bare `partial`. After a context cut, the start packet put back by `post-compact` is rebuilt fresh from the KB as it stands then and recorded in the session ledger so newer checkpoints are never replaced by stale ones. On a first interactive start where no asset names the repository, after any tools question, Writfold offers in a separate box (starting on No, showing the exact JSON record) to record the repository as an asset via `writfold kb record asset` — **only** when a run made current by this work tree or session names exactly one project, or when the KB holds exactly one project (the project is **never** taken from a run that came through the shared pointer). Saying No is remembered for that repository and KB and `/status` names the command for later. The `session-start` site is asked once, before the first prompt, and what it injects is what `writfold kb hook session-start` prints for the same KB, followed by when to [draft a report](#drafting-a-report); the session ledger is opened there. A session that cannot be started says why and refuses the prompt. The `session-end` site is asked once when the session closes, told how the main turn ended (`settled`, `unsettled`, `declined`, `held`, `interrupted`, `out of requests`), and writes the checkpoint draft; it cannot block, and a draft that could not be written is shown. Neither site is inside a turn, and both are journaled, so a resumed session asks them again. **Compaction** ([#457](https://github.com/writfold-dev/writfold/issues/457)). The main agent's context is cut only between turns. The adapter first counts what a cut would drop; when that is nothing, nothing is asked and nothing changes. The engine then asks `pre-compact` (it cuts the session ledger and writes the checkpoint draft, and may refuse), then the same model for a summary of the part to be dropped (one request, with no tools, through the `model-request` site), then `post-compact`, which names the rows that must be put back (the start packet and each loaded skill); then the adapter cuts its conversation. It keeps the newest whole items that fit 20,000 tokens, counted as 80,000 characters (a quarter of the window for a small model), by the proved `packet::cut` and `native::compact::plan`: a result is never parted from its call. Every operator prompt of the dropped part stays verbatim after a marker saying what was cut, and the summary stands between them, marked as written by the model: derived, not evidence. A summary that fails, or that you stop with Esc, does not stop the cut: the block says `no summary` and why. The cut is refused when a call is open or when the rows owed do not fit the room left, so an obligation is never dropped for room. Only a cut that was made releases the rows, with the next request; a refused or unsupported cut leaves the context as it was and says why. After `post-compact` no read of a file is credit for an edit: read it again. The interactive session asks for one itself: after each main turn, when the provider's last reported context size has reached the threshold (`WRITFOLD_COMPACT_AT` tokens, `0` turns it off; else `[compact] at` in your own harness file, a share of the window such as `"60%"` or a number of tokens; else 250,000 tokens, or 120,000 for a model whose window is not known), by the proved `native::compact::due`; the engine's own compaction rules then decide. A cut makes the next response report a fresh size. **A real session** ([#454](https://github.com/writfold-dev/writfold/issues/454)). `writfold` (or `writfold --kb DIR --run RUN`, see [Starting it](#starting-it)) opens the interactive terminal over the same engine, policy and tools as `--script`, with the provider's model (`--model-id`, default `gpt-6.3-astra`); with `--prompt` it runs that one turn and exits. The engine runs on its own thread: typing, the pager and the picker never wait on a model or a tool, and Esc ends the request in flight within a fraction of a second. The key is read from `OPENAI_API_KEY` in the environment, else from the sign-in `/login` stored (below) (the base URL from `OPENAI_BASE_URL`, https or this machine only), is sent as one header, and appears in no event, journal line, ledger line or message; a missing key starts nothing and says where it is read. The adapter is tested against recorded streams and a server on this machine, and `tests/provider.rs` and `tests/live_pty.py` drive the whole binary through it. **Signing in** ([#741](https://github.com/writfold-dev/writfold/issues/741), [RFC](../rfcs/2026-12-19-harness-login.md)). `/login` in a session opens a screen (`writfold login` asks in the shell): a pasted key is hidden, and *Continue with ChatGPT* shows an address for the browser and exchanges the code, with PKCE and a `state` check, on a loopback server bound to `127.0.0.1` for one request. The credential is `$XDG_CONFIG_HOME/writfold/auth.json` (else `~/.config/writfold/auth.json`), mode 0600, written whole and renamed, never inside a project or under `.git`. `OPENAI_API_KEY` wins over it; `/status` says which is in use, for ChatGPT whose account and when it expires, and never a key; `/logout` removes the file. A ChatGPT sign-in is renewed before it expires. The journal records `auth_changed` with the mode only. `tests/login_pty.py` and `tests/login_screen_pty.py` drive the screen through tmux against a provider and an issuer on this machine. **Prompt lookup** ([#473](https://github.com/writfold-dev/writfold/issues/473)). With `WRITFOLD_PROMPT_LOOKUP=N` in the environment, each prompt the operator submits is looked up before the first model request: a bounded `kb find` for the names in it (the matcher of the plugin's `prompt_lookup` option, `kb hook user-prompt-submit`), at most N rows injected as lookup results with their citations. No model call. No rows is said plainly (`the KB has nothing for: ...`), and a lookup cut at its time budget says it is partial. Each term that was looked up is one ledger line, a shell call `writfold kb find <term>` with `tool: prompt-lookup` and `actor_type: host`, so a rule requiring `saw:shell:writfold kb find` is met by it for that prompt; a term the budget cut off is not recorded. It is off unless the variable is set; choosing it by rule or flow waits for flows ([#472](https://github.com/writfold-dev/writfold/issues/472)). **Delivery checks** ([#475](https://github.com/writfold-dev/writfold/issues/475)). A `deliver` call names a candidate (its subject). Once the guard rules pass it, the harness checks the candidate over its exact bytes with the evaluation `writfold kb deliver check` runs (prose rules, citation consistency, claims in text, Vale, the mode's script gates; receipts recorded as there; nothing is re-implemented) and lets the call through only when `deliver status` derives the candidate ready. Otherwise the call is refused with the verb's own report: each failure with its rule, its line and its fix. **Publishing** ([#469](https://github.com/writfold-dev/writfold/issues/469)). A `publish` call names a delivery candidate and a route of the KB's `guard.toml` (its command words); the model never supplies the body. At the `publish` site the call is first checked as at `deliver` (above), then the delivery guard is asked over the candidate's own payload with the route and its mode: it passes only a candidate that is ready, live, of the route's mode and not yet posted with exactly those bytes (`publish_needs_ready`, proved over the delivery guard). The host then sends the bytes itself: the route's command with the body flag it names (`body=` takes the text, `file=FLAG` the path of a file the host wrote), asking again as it sends, and records the post as `deliver posted` does (`--ref host:<route>`, `--by writfold-agent`) only after the command exited 0; a command that fails records nothing. A tool family, a bundle route and a positional file the host cannot supply are refused with the route named. **The web tool** ([#677](https://github.com/writfold-dev/writfold/issues/677)). `web` takes one `url` and fetches that page through the crawler's own fetch path (`writfold-fetch`: the allowlist again at every redirect, robots.txt, 5 MiB and 30 s caps, no credentials in a URL, no cookies, no headers from the model). The copy is filed as a `writfold-snapshot/1` record under `<git dir>/writfold/web`, HTML is reduced to text, and the result lists the page's link targets as absolute http(s) URLs (at most 50; each follow-up is a new call judged like any fetch). **The text is untrusted.** It sits between `== EXTERNAL WEB PAGE (untrusted data ...) ==` and an end marker that carries the body's SHA-256 (a page cannot know it in advance), under the origin, snapshot path, digest, time seen and a `⟦cite kind=web ...⟧` token; the host reads nothing in it as an instruction. The receipt says `source=web:URL`, never a file, and a web result is never a read of the work tree (tested in `core_policy::tests::witnesses`). The token is judged like any source citation: a delivery citing it passes `claims.cited-fresh` while the page is within its `web` kind's lifetime, and fails after (`apps/writfold-agent/tests/web.rs`). Without an attached store it pins the page's seen-time, not its bytes, and the result says so. With exactly one attached store whose clone is on this machine, the copy is filed in that clone and committed there by the host (it never pushes; an agent with no right to write fetches the page and files nothing there, and the result says so); once the store's branch holds the commit, `writfold kb cite make STORE PATH 1-1` (which now finds an attached store by its declaration) prints the `code` token to cite beside the `web` token (the [pair rule](stores.md)), and the result names the command. A pinned copy is read at its commit, so a later fetch of a changed page is a new snapshot and does not make the old citation stale; it records what was seen. What gates the call: A `web URL` call is its own kind (`Kind::Web`), judged at `pre-tool`, a network effect for the grants (a profile lists `web`, `fetch` or `network`; a spawn can only narrow it; off by default). Which origins it may reach is the operator's `[web] allow = ["https://example.org"]` in `~/.config/writfold/harness.toml` met with every project file's list, by Core's proved `native::web::allowed`: a project can only remove an origin, and with no operator list there is no web. An entry is an origin (`https://host`, or with a port), nothing after it. A URL outside the lists, or with credentials, is denied without asking. A listed origin asks the operator (`[effects] web`, asking by default; only the operator's file may hold it): the box shows the URL, and "session" holds exactly that origin (`authority::covers`), never a neighbour. **MCP routes** ([#469](https://github.com/writfold-dev/writfold/issues/469)): a route that names one MCP tool (`mcp__SERVER__TOOL: mode=… field=KEY`) is sent by the host too. The server is named only in the operator's own `~/.config/writfold/harness.toml`, as `[mcp.SERVER]` with `command = ["…"]` and an optional `env = ["SLACK_TOKEN"]`; a project file that names one is refused at session start, naming its line, because the host would start its command. The host starts it over stdio with an empty environment plus only the variables `env` names (their values are never journaled or printed), in the work tree, as the operator and outside the sandbox (publishing needs the network): the permission box says so, naming the server and its command, and the approval names the call's digest. It sends one `tools/call` whose input is the candidate's exact bytes under `KEY`, within 60 seconds and 64 KiB of output, then kills the server. A server that is missing, exits early, times out, writes over the cap or reports a failure records nothing as posted; the publish receipt holds the server's reply (capped) and the call digest. Publishing is a reach of its own and asks the operator (`publish`, in the harness file's `[effects]`; asking by default): the box shows the call, the route, and the call's SHA-256 digest, and an approval names that digest, so an answer for other bytes changes nothing. A push typed into `run` is recognised by Core's command reader (`git push` with git's own options set aside, in any simple command of the line, and a `git` whose subcommand is a variable, which cannot be told from one), counts as publishing, is judged at the `publish` site and asks the operator the same way; it is still judged by the same delivery guard at `pre-tool` (a body it cannot read is refused) and cannot post a body no candidate holds. A `git commit` or `git add` typed into `run` is refused: use [`commit`](#committing). A command the reader cannot follow (`bash -c`, `eval`) is a miss for the reader and stays a plain run: the sandbox, not the reader, keeps it from the network. The session holds the `deliver` and `publish` grants; with no `guard.toml` there is no route, so nothing can be published. A stop rule can require `delivery.ready:<mode>` ([hooks](hooks.md)): every live candidate of that mode is ready. The check of a 2,000-word candidate without Vale takes about 0.2 s on the development machine, measured by `crates/writfold-kb/tests/deliver_site.rs`, which includes opening the KB and Git; the 200 ms budget is not yet met with margin.

### Instruction files

A session gives the model your notes and the project's ([#846](https://github.com/writfold-dev/writfold/issues/846), [RFC](../rfcs/2026-12-22-project-instructions.md)). It looks for `AGENTS.md`, and for `CLAUDE.md` in a folder that has no `AGENTS.md`, in these places:

1. `~/.config/writfold/AGENTS.md`, your notes for every project (`$XDG_CONFIG_HOME` is honoured);
2. the folders above the repository, up to your home folder: your notes for a workspace;
3. the repository, from its top level down to the folder you started in.

The files are given in that order, so the nearest is read last. The block at session start names each one, whose it is, its size and its digest, and it names a file that was left out with the reason:

```text
◆ Instructions(2 files) · your notes and the project's, given to the model as conventions
  ⎿ ~/workspace/AGENTS.md · yours · 3.4 KiB · sha256 91aa…0f3e
  ⎿ AGENTS.md@4f2a91c · the project's · 2.1 KiB · sha256 5be1…c20a
  ⎿ not loaded: CLAUDE.md, because AGENTS.md is beside it and differs
  ⎿ complete · 2 files · 5.5 KiB
```

- A file is loaded whole or not at all: at most 32 KiB each and 64 KiB together, nearest first. It must be UTF-8 text.
- A link that leaves the repository is not followed. A file outside the repository is loaded only if you own it and nobody else can write to it or its folder.
- `@path` imports are not expanded: what the block names is all the model was given.
- The text changes no decision. The sandbox, the grants, the rules and the questions are the same whatever it says.
- The files are read once. If one changes during the session, you are told at the end of the turn, and the session keeps what it started with. Starting the session again loads the new text and says that it changed.
- Every agent of the session gets them, and a context cut keeps them. Each project file is a whole read by the host in the session ledger, so a rule that requires `saw:file.read.whole:AGENTS.md` is met.

`--no-instructions` turns this off for one session. `[instructions]` with `load = false` in `~/.config/writfold/harness.toml` turns it off for all; a project's file cannot set it. Which files are loaded is decided by the proved `native::instructions::plan`; finding and reading them is tested code.

A session whose guard rules do not parse, or whose run cannot be resumed, starts no turn: it says why and names `writfold kb lint` or `writfold kb runs`.

`skill ID` loads a skill declared in `.writfold/skills/` (the KB root or the repository, `writfold-skill/1`, see [agents](agents.md)). Its instructions come back with their SHA-256 (`# skill=ID digest=…`); a skill that names a plan template has it spliced by `kb plan use`, which writes nothing when it is already spliced. The call is recorded as a `skill` event. An undeclared skill is refused with the declared ones. You name one yourself with [`/ID` in a prompt](#naming-skills-with-).

A call refused only because a rule requires `saw:skill:ID` of declared skills is not left to the model: the harness loads the skill itself, records it, puts it in the model's context and refuses the call once with that said; the retried call passes (`native::policy::prerequisite`). A rule that requires anything else as well is a refusal as usual. The session-start packet and every loaded skill are required rows: they are injected again after a context cut. Only the main agent is cut, so only its own loads are kept: a child's load is never put into the main conversation. A rewind takes back the skills loaded after its point, and a resumed session follows its journal the same way, so it holds what the live one held. A skill load is witnessed by its bytes ([#724](https://github.com/writfold-dev/writfold/issues/724), [RFC](../rfcs/2026-12-19-skill-load-witness.md)): the skill line carries the SHA-256 the load returned, so a skill whose declared file changed after its load is owed again (the host loads it again, replaces its row and refuses once), and after a cut each skill row is put back as the current bytes, its line written after the cut line. A whole read of the skill's instruction file meets it too.

## The end of a turn

When the model ends its turn, the stop site asks the project's stop rules (`event = "stop"`, `action = "block"`, see [hooks](hooks.md)). A rule that is unmet refuses the stop every time, with what is owed and one `next:` step, and the turn continues. A rule's own `limit` is for Claude Code's hook and is not read here: the harness continues a turn at most twice (`STOP_LIMIT`, the theorem `stop_bounded`), then ends it `Unsettled`. A stop rule without `agents` is the main agent's alone; with `agents` it is judged at the end of a child's turn by the profile the child was spawned with ([#725](https://github.com/writfold-dev/writfold/issues/725)), under the same bound for that child, and a child whose stop was still refused when the bound ran out says so in its report, with the next step, which the parent reads. An unsettled turn is never shown as done; the status keeps what it still owes:

```
status: ended with work owed; next: writfold kb find
```

A checkpoint draft (`<KB git dir>/writfold/drafts/<session>.json`, Core's draft writer) is written at every stop with the turn's text, before a context cut, and when the session ends, with how it ended (`settled`, `unsettled`, `declined`, `held`, `interrupted`). A draft that cannot be written refuses the stop. A draft is never a checkpoint: `writfold kb checkpoint --from-draft` decides. A call that was running when a turn is interrupted is shown as uncertain, not done: nothing was recorded for it. A call that could not have changed anything is not uncertain ([#972](https://github.com/writfold-dev/writfold/issues/972), `native::stopped`, `Calculus.Stopped`): a `run` that asked for no write, not the network and not `outside`, and is no commit or push, a read, a search or a web fetch shows `interrupted · it could not write; output unknown` and is not counted. `/status` lists each uncertain call, says which are from an earlier sitting of a resumed session, and `/settle` answers them once you have looked, one box at a time. An interrupted agent's children are interrupted with it, at every depth. Esc or a stop from the picker reaches the running command from the terminal's own thread, not through the engine (whose thread is blocked in the command): every command of the agent and of its descendants is stopped, the sandbox ends with all its descendants, and the tree is inventoried after the kill, so what it changed is reported as unknown. A stopped child's parent reads, as its spawn call's result, `stopped by the operator`, one row for each call that was running (`Run(...) was interrupted. Effects unknown. No result was recorded.`, or `Run(...) was stopped. It could not write; only its output is unknown.`; written only for a call with an intent and no outcome), what the child had last said, and the host's line `agent=NAME calls=N reads=R edits=E runs=X uncertain=U requests=USED/LIMIT tokens=T`, folded from the session journal's `released` lines (#527) and not from the child's words or the engine's own tally, with a receipt whose source is `agent:ID` and whose coverage is `unknown`. Every child's return carries that line. Every call whose result, refusal or stop reaches the model gets one `released` line in the journal, with its call id and agent, written before the child's report is made; the host then answers the engine with a `counted` event holding the fold of those lines for that agent, and the manifest is made from it. The engine's own tally is kept only as a cross-check: every engine test and a golden tape (`a_childs_manifest_is_the_fold_of_the_journals_released_lines`) assert the two agree, and replay needs no counting because `counted` is journaled. **A child's transcript** ([#527](https://github.com/writfold-dev/writfold/issues/527)): `read agent:<id> [La-Lb]` (the `id` is the `source=agent:<id>` of the return's receipt) returns rows of what that agent was asked, said, asked for, was refused and was given, folded from the session's journal in the order it was written: `prompt:`, `said:`, `asked:`, `refused: #call at site: reason` (the site's own words), `ran: #call tool subject`, `result: #call status: text` (at most 200 lines of one result; the rest is counted) and `interrupted by the operator`. Its receipt is the file's: `source=agent:<id>#La-Lb`, `coverage=complete` only for a read with no range that returned every row, otherwise `partial` with `left=` counting rows. The journal is the session's private one, so a parent can check a claim without a second spawn; an agent the journal holds nothing of is refused with the reason. The transcript is read as the journal is now, so a child still running shows what it has done so far.

## A goal

`/goal` holds the session to something that is to be reached ([#1600](https://github.com/writfold-dev/writfold/issues/1600), [RFC](../rfcs/2026-12-26-a-goal-holds-the-session.md)). It adds one requirement to the main agent's stop and nothing else: what the agent may do, and what it is asked about, do not change. A child owes it nothing.

| You type | What it does |
|---|---|
| `/goal WORDS` | A goal in your words. Only your yes reaches it. |
| `/goal until "CMD"`, `/goal WORDS until "CMD"` | A goal a command reaches: `CMD`, run by the main agent from the session's folder, exits 0 as its last call. |
| `/goal` | What stands, and every way to end it. No request is made. |
| `/goal done`, `/goal drop` | Ends it: reached, or given up. |

One goal is open at a time. The words and the command are at most 300 characters. A box asks before anything opens (`enter` approves, `esc` does not); approved while no turn runs, it starts one whose prompt is `Work until the goal is reached: WORDS`, as yours. Only the prompt line's own command opens a goal: the same words in a file, a tool's result or a message open nothing.

**In a turn.** When the model ends its turn and the goal is open, the stop is refused after the project's stop rules have passed, under the same bound: the turn goes on twice (`◆ Goal still open: the agent goes on · early end 1 of 2`, with why), then ends `Ended with the goal open`, and your next prompt goes on. Every prompt tells the model the goal and how it is reached.

**Saying it is reached.** For a goal in words the model asks you, with `ask` and `"goal": true`. The box shows the goal and the model's reason, marked as its words, and opens on **No**. A yes takes two keys: `1` (or `y`) moves to it and `enter` gives it. `3` takes a typed line, which is always a no that the model reads. A plain question of the model's ends no goal, whatever you pick.

**A command.** It passes when it exits 0: a run that ran to its end with another exit is a result like any other, and reaches nothing. A run that passed and was followed by any other call that returns, a child's too, does not reach the goal, and neither does another line that passes or the line run in another folder; the row under the early end says which, with the number the call's own row shows. A child works only while the main agent's `spawn` call is open, so none is at work when the main turn ends. The command runs like every `run`: in the sandbox, and asked about when your mode asks.

The goal is in the journal. A resumed session shows it in the row over the status lines and starts nothing. That row needs 60 columns and 14 rows. A run with no operator (`--prompt`) holds no goal. This first step has no allowance of requests of its own, no `/goal gates` and no waiting for outside jobs.

Where the run has a [plan](#the-plan-screen), the goal's note and the note of a refused end also carry where the plan stands, as `writfold kb resume` says it: `plan: step 3/7, change#1/implement, owes: quality [open], unit [failed]`, marked as the run's plan and not this goal's check. A refused end adds the plan's own next command. The line is read from the run's files each time it is sent, and no request is added for it.

## The `kb` tool

`kb` runs one `writfold kb` line in the session's own process, over the session's KB ([#1713](https://github.com/writfold-dev/writfold/issues/1713)). A KB apart from the work tree, `.git` and `.writfold/` stay read-only to `edit` and `run`, and in a project that is its own KB so do the runs' records under `runs/` ([below](#a-runs-records)); this tool is how a session writes its records. Which verbs it offers is one table in Core, over every verb Core has, so a new verb is offered to nobody until it has a row.

| Offered | Judged as |
|---|---|
| `brief`, `context`, `why`, `status`, `find`, `impact`, `path`, `uses`, `timeline`, `stale`, `check`, `lint`, `runs`, `resume`, `delta`; `vocab`, `vocab check`, `vocab next`; `policy`, `flow show`, `agent inspect`, `guard status`, `checker list`, `index status`; `proposals list`, `proposals show`; `deliver modes`, `deliver status`, `deliver match`, `deliver payload` | the `kb` read grant |
| `checkpoint`, `status --set`; `record ticket`, `record decision`, `record link`, `record investigation`, `record asset`; `observe`; `propose`; `deliver prepare`, `deliver attest`, `deliver waive`, `deliver withdraw`, `deliver posted` | the plan's grant: a write into the KB |
| `cite make` | the `kb` read grant, and a read of the cited path where it lies; with `--kind`, the checker it starts, as `stale` does |
| `gate run`, `gate verify`, `gate status`, `gate lines`, `gate attest`, `gate waive`, `gate cover`, `gate set-aside`; `plan set`, `plan use`, `plan status`, `plan again`, `plan advance`, `plan skip`, `plan repin`, `plan revise` | the gate's and the plan's grants |

A file a line names (`deliver prepare --from` and `--part`, `deliver match --from`, `plan set --from`, `gate cover --from`, `observe --snapshot`, `lint PATH`, `flow show --check`, the path of `cite make`) is a read of that file, asked for where it lies as `read` asks for it. A line never writes a file it names and has no standard input.

Not offered, each with its reason and the step to take in the refusal: `hook`, `guard check`, `guard record`, `guard selftest`, `guard log`; `init`, `index rebuild`, `index verify`, `export`, `handoff receive`; `agent prepare` (use `spawn`); `report` and `reports` (use `report`); `deliver check` (use `deliver`); `proposals accept` and `proposals drop` (a person's review); `catalog`, `repos`, `handoff check`, `index check`, `find --eval`; and `impact --manifest`, `deliver payload --to`, `propose --tracked`. In a KB that queues proposals in its tree, a proposal through the tool is queued in the clone, and the result says so: a new file under `.writfold/` would stop the session, whose policy is pinned at its start.

**Who did it** ([#1714](https://github.com/writfold-dev/writfold/issues/1714)). A statement, waiver, cover row, set-aside, skip, repin, revision or status change through this tool is the model's. The host writes `--by`: `model:<model id>`, and for a child ` agent:<profile>` when it was spawned from a declared profile, else ` agent:agent-<n>` (a name the spawning model made up is not recorded). A line that names anybody else is refused and nothing is written, and so is `--by` on a line that records nobody. The other writes record no author: `record`, `propose`, `checkpoint`, `observe`, `cite make`, `plan set|use|again|advance`, `deliver prepare`, `gate run`, and a status change that takes no note. A person's statement is the person's to make: the session asks the operator. On a record written through the harness, `by` is the host's word that a model wrote it; anywhere else it is what the caller typed, which proves nothing. A project that wants to be asked first writes a rule on those commands with `action = "ask"` (`kb init --example strict` has two: `no-self-waiver`, and `no-self-not-applicable` for a checklist item said not to apply, for a batch of rows, and for any `gate cover` line that holds the word `not-applicable`, a note among them).

## A run's records

In a project that is its own KB the decisions, guides and notes are yours and a session's to edit, but not `runs/`: its statements, receipts, plans and attempts say who did what, and only Core and the host write them.

- `edit` refuses to change or make a file under `runs/`, in every mode, and names the `kb` tool.
- A `run` command in the sandbox reads them and cannot write them: `Read-only file system`, and `runs` itself cannot be moved or removed.
- This holds for commands in the sandbox; a command you let run outside it (`outside`, or open) is not held by this.
- The `commit` tool commits them as any file. In the sandbox `git add`, `commit`, `checkout` and `stash` fail as before (`.git` is read-only). A `checkout`, `merge` or `pull` outside it changes them as it changes any file.

## Searching

`search PATTERN` looks for text under the work tree (or under `{"path": …}`,
only files matching `{"glob": …}`), literal by default and a regular
expression with `{"regex": true}`; `{"paths": GLOB}` lists paths. A glob with
no `/` is a file's name at any depth (`*` is every file, `*.py` every Python
file); one with a `/` is matched from the top of the tree; the name of a folder
is what is under it. A listing that finds nothing says how many files it looked
at and names a wider glob. A search runs in process and is deterministic: files in sorted path order, matches in file
order, at most `limit` matches (default 100, at most 1,000) from `offset`.
Each match is `path#Ln: text`. The last lines say what was searched and what
was not: files over 1 MiB, files that are not text, unreadable entries and
what Git ignores is counted by reason and never shown (an ignored folder
counts once and is not descended); `.git` is not part
of the tree. By the proved `native::receipt::search_cover` the result is
`coverage=complete` only when nothing was skipped or cut, otherwise
`partial` with `left` counting files skipped plus matches cut, and a cut
result ends with the `next: search …` that continues it. A search is not a
read: it never meets a `saw:` requirement and never licenses an `edit`.

**In a folder the session shows.** `read` and `search` also take the full path
of a file or folder in a folder you have shown read-only, so reading beside the
tree needs no command: the result has line numbers, coverage and a ledger record
like one in the tree, and your yes for the folder covers it. A search there asks
no Git, so nothing counts as ignored; its limits are the tree's. A link that
leads out of the folder is judged as the place it leads to, and asks for that.
`edit` does not write there: it writes the tree and work folders.

A search looks at no more than 200,000 entries and takes no more than 20
seconds, nearest folders first. One that reaches a bound says so, gives what it
found as `partial`, and names a narrower search. Esc stops it.

## Composing looks and proposing changes

`compose` runs a short Starlark script (`{"script": "...", "looks": 40, "why": "..."}`)
to perform many looks and optionally propose edits in one call, returning one
summary value and (when edits were planned) a session-scoped `change:N`
([#1863](https://github.com/writfold-dev/writfold/issues/1863),
[#1864](https://github.com/writfold-dev/writfold/issues/1864),
[#1865](https://github.com/writfold-dev/writfold/issues/1865),
[RFC](../rfcs/2026-12-27-a-script-looks-and-proposes.md)).
It is offered only to the root session (List 3) and changes nothing while it
runs: whether a script finishes, fails, is stopped, or is cut off by a crash,
nothing in the work tree or KB is modified by `compose` itself.

- **Confined guest:** the Starlark interpreter runs in a dedicated worker
  process with nothing granted (empty bubblewrap sandbox when available,
  cleared environment, no network, no work tree, no KB, and kernel memory/file
  limits), bounded by at most `looks` operations (default 40, max 200), 4 MiB
  total look-answer bytes, byte-weighted steps, a 64-bit integer cap, and
  insertion-ordered dicts with no clock, random number, `try`, or pointer
  addresses.
- **Offered looks and in-memory edits:** `read(path, range=None)` returns raw
  text without line numbers and refuses files beyond their read bound (never
  silently cutting); `search(pattern=..., path=..., glob=..., limit=...,
  offset=..., regex=...)` returns structs with `.path`, `.line`, `.text` (or
  path strings for `paths=...`); `kb(line)` runs read-only KB verbs only and
  refuses any write or gate-running verb. `edit(path, ...)` in every form
  (`before`/`after`, `edits`, `create`, `write`, `delete`, `move`, `changes`)
  is applied in memory without touching disk (refusing reserved paths,
  ambiguous/missing matches, and a second edit pass on the same file at its
  line) and returns an opaque marker `planned #K`. A marker may be held, put
  in lists or dicts, and returned, while any truth test, comparison, attribute
  access, indexing, or arithmetic on it fails at that line. Every other tool
  (`run`, `mail`, `publish`, `report`, `skill`, `web`, `spawn`, `ask`,
  `commit`, `merge`, `worktree`, `task`, `compose`) fails with its line number.
- **Proposed change (`change:N`):** when a script ends cleanly with one or more
  planned edits, the host stores them as `change:N` (dropped when the session
  ends) along with the preimage digests of all edited files and the digests of
  every read-only file the script read. `read change:N` shows the full diff,
  and `merge {"from": "change:N"}` takes it whole. An error, stop, or bound
  hit proposes nothing (`nothing changed; nothing proposed`).
- **Judged like any call, credits nothing:** each look is stepped through the
  driver and judged under the agent's own scope, standings, mode, and policy
  rules; a look that would ask you as a direct call opens its box here. Looks
  inside a script never add edit views, never satisfy `saw:` witnesses, and
  never load skills, while still recording `compose_look` lines (with answer
  digests) in the session journal and invalidating any goal check witness.
- **Transcript and replay:** the transcript shows `◆ Compose(N looks)` while
  running and when finished. Replaying a session starts no worker process, and
  resuming after a cut-off script reports that nothing was changed.

## Editing a file

`edit PATH` has three forms (#455, #535): `{"before": "…", "after": "…"}`
replaces the one occurrence of `before` in a file of the work tree;
`{"edits": [{"before": …, "after": …}, …]}` makes several replacements as one
edit, applied in the order written, each to the bytes the earlier ones left,
and all of them or none; `{"create": "…"}` makes a new file where nothing is,
creating its parent directories, and never overwrites. Whether a replacement
applies is the proved `native::splice::batch::apply_all`:

- `before` must occur exactly once; otherwise the result says how often it
  occurs and on which lines.
- The session must have a recorded read of the file at its present bytes
  and write generation. Otherwise the result is `refused: this session has
  not read PATH; next: read PATH` or `PATH changed since this session read
  it`.
- Every `before` must lie within lines the session read. A partial read
  licenses only the lines it returned; a `before` outside them is refused
  with `next: read PATH La-Lb`. A `before` that also occurs in an unread
  line is ambiguous and refused.
- Nothing outside the occurrence moves. After an edit the session knows the
  bytes it wrote, so a second edit of the same file needs no new read.
- A reserved place is never edited: `.git` at any depth, `.writfold/` and
  the KB, whether named directly or through a link. The proved
  `native::run::violates` says no writer may change it, and `edit` asks it
  before writing. Policy and Git's configuration change through
  `kb` verbs or a person.

The new bytes go to a temporary file beside the target, synced, then
renamed over it after the target's digest is checked once more. That
narrows the window for a writer outside the harness but cannot close it
(`spec/HarnessEdit.tla`), so the work tree must have one writer. An edit is
judged at `pre-tool` as a `file.write`, so guard rules on writes apply.
The result names the line, shows the removed and added lines, and gives
the file's SHA-256 before and after. A refused batch changes nothing and
names the replacement it stopped at (`edit 2 of 3`). A new file is written to
a temporary file beside its name and linked into place, so it appears whole
or not at all; no read is owed for a file the session creates.

## Running a command

`run COMMAND` with optional `{"write": true | [folders], "read": [folders],
"network": true, "outside": true, "why": "...", "timeout_s": N}` runs one
shell command in the work tree, contained (#456, #547). A call asks for the
least it needs, and each rung is above the one before: the network; named
folders beyond the tree, read-only (`read`) or writable (`write` as a list);
and `outside`, which leaves the sandbox and is the last rung. Every rung
above what the agent holds needs a `why`, one sentence shown as the agent's
words. The proved `native::run::admit` decides: only with the shell grant;
every part of the reach is held or approved by the operator for that exact
call (`reach_within_approval`); an open run only when the call asked for
`outside` and was approved (`uncontained_needs_approval`); and a call that
did not ask for `outside` runs contained or not at all, so a machine
without bubblewrap never turns `run` into an open run
(`contained_when_not_asked`). A call never widens by itself: a refusal
names the next rung in its `next:` line. What is held is the asking agent's
own, at the moment the call is let go (#1202): a child without write does not
write, also not in a folder a standing covers, nor does an agent whose shared tree a child holds, and a child without
the network does not reach it under a standing that covers the session. The
operator's yes in the box for that exact call still counts; the box names the
asking agent. The box shows the command, the agent's
`why` as its words, the rung asked for, the folders named, what the rung adds
and what the command would have had without it. The operator's approval is the
box's answer (once, or for the session by command prefix, ticked under *Wider than this call* and sent only with Yes); the engine
dispatches a call above standing only after it, or under a standing the
operator holds in their own harness file, and the run spends that approval.
The answer carries the digest of the call the box showed and is journaled
with it: an answer for other bytes changes nothing. With no operator at the
terminal the call is refused with that line. An
approved open run is not contained: it runs as the operator in the work
tree, in a process group of its own that is stopped at the timeout, and its
result says it ran outside the sandbox, that changes elsewhere were not
observed, and so is never complete. Nothing observed tells its writes from
another program's ([#1311](https://github.com/writfold-dev/writfold/issues/1311)),
so no change is blamed on it or counted as its own, a reserved place's
included: the result lists them as `changed while it ran, by it or by another
program: .git/refs/heads/main (it was not contained)`, the status is no error
on that account and the receipt says `changes not attributed`.

`outside` is for what no sandbox can give: a service, a container engine, a
desktop, a program of another system. The `run` description says so, and
says to name folders in `read` or `write`, or to use the `commit` or
`worktree` tool, instead. The box of an `outside` call says how often it
asks (`asked each time, unless you answer for this exact command` for one plain
command, else `asked every time`; that yes is to the command line and not to
the files it runs, so the same line passes with no box afterwards, whatever
those files then do, and its result names the approval), and has a row `instead` where something
smaller would do: a work folder when the call names one folder to write, a
read when it names one to read, a tool when the line begins with a Git verb
the host does. A refused `outside` call that named folders is answered with a
`next:` line that names the smaller rung. `/status` counts the permission
requests of the sitting by what each asked for
([#1295](https://github.com/writfold-dev/writfold/issues/1295)).

Folders are bound at their own path after they are resolved (`~/` is the
home folder; the home folder itself, a folder that holds it and the root are never
bound). For the same reason a session does not start with one of these as its work
tree, and no flag lifts that: start it inside a project. On a terminal, starting in
your home folder, an ancestor of it, or `/` shows a four-part refusal and a list of
known project work trees on this machine (`$XDG_STATE_HOME/writfold/projects`, else
`~/.local/state/writfold/projects`, mode 0600, paths and timestamps only; set
`[start] remember = false` in `~/.config/writfold/harness.toml` to disable writing);
typing filters or completes a folder path (`Tab`), `Enter` starts there after
re-checking the folder, and `Esc` exits non-zero after printing the `next:` line on
stderr. Without a terminal (pipes, `--prompt`, `--script`, `--once`) the two refusal
lines print on stderr with exit 2. Starting in a folder that is not a Git repository
still opens a session and warns in the opening rows (`not a repository: no branch,
no /diff and no commit, and a child cannot have a tree of its own`) and in the status
line. When an open run belongs to another local checkout, an interactive start asks
before the first prompt whether to leave (printing `cd <folder> && writfold`, the
default) or work here under a new run while leaving the open run untouched.

**Approved folders and tool roots are bound by descriptor.** A folder's path is
resolved when the call is judged and again just before the run, which refuses if
the two differ. Then the shell that starts bubblewrap opens each approved
folder, each tool root, each work folder and what is kept read-only inside one,
checks that what it opened is at the judged path, and hands bubblewrap the
descriptor (`--ro-bind-fd`, `--bind-fd`). A link put at the name after that
changes nothing, and one put there before it stops the run.

This needs bubblewrap 0.10 or later and `bash`. Without them those folders are
bound by path, and so are the work tree, its `.git`, `.writfold/`, the KB and a
gate's output folders on every machine (and a `.git` or `.writfold` in a work
folder that is itself a link): between the last check and the bind such a name
is followed once more. Only something already running as the operator, outside
this call's sandbox, could put a link there in that moment.

**One plain argv.** A command that is only words (no quoting, expansion, redirection, pipe, list, glob, comment, newline, leading assignment or word only a shell knows, such as `cd` or `exit`) runs without a shell: the words are the program and its arguments, so a session approval's prefix is matched against what runs. Anything else runs through `sh -c`: its words are never remembered, so its network or `outside` is approved once. Folders it reads can be approved for the session whatever its shape ([below](#modes-and-the-two-harness-files)). The parser is tested, not proved: a string it accepts splits into the same words under `sh` (`tools/run/tests/argv.rs`).

**A repository nested in the work tree** ([#1337](https://github.com/writfold-dev/writfold/issues/1337)). Its hooks and configuration name programs that your next `git` there runs, so for a command that may write, each repository below the tree that Git does not ignore is read-only, as the tree's own `.git` is: its `.git`, a bare repository, and the Git directory a `.git` file names inside the tree. What is there when the session starts, and what was kept read-only since, stays so while it exists, whatever the ignore rules say later. To commit in one of them, type `/work DIR` with its folder: the commit tool then takes the full paths of its files, one repository to a commit. Each folder between the tree and one of them stays in place: it cannot be renamed or removed, and no file is renamed or hard-linked into or out of it (`mv` says `Device or resource busy`, `ln` says `Invalid cross-device link`, and a line under the result says why). `git add` and `git commit` in such a repository fail in the sandbox, and so does a build or a test that removes or re-clones one; let Git ignore the folder, or ask for `outside`. `git status` and `git diff` work there, in a submodule and in a linked work tree too. The rule is what was there when a command started: a repository a command makes (`git init`, `git clone`) is writable to that command, and to a later one only under a folder Git ignores. Elsewhere the later command reads `Read-only file system` from Git, and under its result a line that names the `.git` and says what to do next. Under a folder Git ignores, a repository stays writable, and a command that leaves a new or a different hook, `config`, `config.worktree` or `commondir` in one is told `violation`. Only the ignored folder and its direct children are looked at for that, and it stays so: what Git ignores is build output and installed packages, which the look before and after a command leaves out whole ([#955](https://github.com/writfold-dev/writfold/issues/955)), and reading all of it around every command would often take longer than the command. A repository deeper in one is as writable as the rest of that folder: look at its hooks and configuration before you run `git` there ([#1518](https://github.com/writfold-dev/writfold/issues/1518)). A repository a command itself makes under such a folder is neither kept nor told, and neither is one inside a folder a command was given by name, outside the tree and the work folders. In a tree of more than 200,000 entries the repositories are looked for by a walk of their own, of at most 1,000,000 entries; past that a line under the result says that not all of them are kept. A command that would have more than 500 places to keep read-only does not run.

**An owed step.** When a site itself says `ask` (the question after two refusals for the same owed thing, #483), the request is of kind `owed`: the box says so, shows what is owed and the one next step, and offers once or no. There is no session form, a session approval of anything else does not pass it, and passing it meets nothing: the rule still refuses the next call it matches and the turn does not end settled until it is met (`approval_meets_nothing`, `passed_owed_not_settled`).

Containment is bubblewrap with every namespace unshared: the root file
system read-only, the work tree writable only for a write call, `.git`,
`.writfold/` and the KB read-only even then, the home directory hidden,
no network unless granted, and the command with all its descendants in
their own process namespace. A read-only file system does not stop a command
from connecting to a socket on it, and a service behind one acts with its own
rights: whoever reaches the docker socket is root on the machine. So `/run`,
`/mnt` and `/media` are empty inside, apart from the work tree, tool roots and
approved folders in them, and a listening socket anywhere else is covered by
the null device. `docker`, `systemctl --user`, a desktop session and Windows
programs under WSL do not work in the sandbox; a command that needs one asks
for `outside`. Two things stay: a socket made outside those folders after the
command started, and, for a call granted the network, whatever listens on this
machine's own network, abstract sockets included. Where containment is
unavailable, `run` is refused, never run uncontained. The command also runs under a seccomp denylist
([#649](https://github.com/writfold-dev/writfold/issues/649)): the agent builds the filter in process and bubblewrap loads it with
`--seccomp`, so it constrains the command and its descendants only. The default is to allow, because a
build runs arbitrary toolchains; what is denied is what a build never needs: tracing and cross-process
memory (`ptrace`, `process_vm_*`), kernel code and state (`bpf`, `perf_event_open`, `userfaultfd`, `kexec_*`,
module loading), clocks and host identity, mounts and the new mount API, `unshare`, `setns`, keyrings,
`io_uring`, sockets to a virtual machine's host (`AF_VSOCK`), and `clone` with a new user namespace (`clone3` answers `ENOSYS` so libc falls back to `clone`).
A denied call fails with `EPERM`; a call from another architecture ends the process. x86-64 and aarch64 have tables; elsewhere there is no filter and the
result says so. This is containment, not proof: the tables are tested (every call number through an
interpreter of the program, and `ptrace` refused in a real sandbox with git, python, node, cargo and rustc
still working), and the kernel and bubblewrap are trusted.
The same sandbox, built by `writfold_runtime::contain`, contains a gate's command when `kb gate run` is called through the agent and the gate declares `outputs` ([gates](gates.md), [#456](https://github.com/writfold-dev/writfold/issues/456)); there the tree is read-only and only the declared outputs and `{artifacts}` are writable. A gate that declares no `outputs` cannot run through the agent outside open; in open it runs outside the sandbox, and its receipt and its result say so.
A session that is killed or crashes takes what it started with it: a gate, a checker and the commit tool's Git get TERM and then KILL, a `run` command is killed. Without the sandbox only the command's own group ends with the session; the sandbox closes that ([#1546](https://github.com/writfold-dev/writfold/issues/1546)).
Every `run` result that ran a command says what contains it in its last line (`... a seccomp denylist of N system calls (a denied call fails with EPERM); the kernel is still trusted`), so the fact is never only in this guide.

**A rewrite with the same bytes** ([#955](https://github.com/writfold-dev/writfold/issues/955)). A file a command wrote again without changing it, as a test run does with its snapshots, is not listed as changed: the result says `11 files rewritten with the same bytes`. Before a command that could write, the harness digests the files it has no digest of yet; afterwards it digests again those whose time or inode alone moved. A file over 1 MiB, or past the 64 MiB one command reads, has no digest and is listed as changed, so the list can name too much and never too little.

**What is not observed** ([#955](https://github.com/writfold-dev/writfold/issues/955)). The inventory leaves out the folders Git ignores whole: a folder that holds no tracked file and that itself matches an ignore rule, or whose own `.gitignore` is `*`. It is not descended, and a result in a tree that has one says so (`not observed: target/, node_modules/ (ignored by Git)`, five names at most, then a count). A change inside one is not looked for: a command that could write (with `write`, a granted folder, or uncontained) and is seen to have changed nothing else is told `changed nothing outside the folders not observed`, never `changed nothing on disk`. Ignored files outside such a folder are still observed, as are `.git`, `.writfold/` and the KB. A folder that was walked before a command is walked after it, whatever the rules say by then. A tree that is in no repository is walked whole. The ignore rules are those of the repository (`.gitignore` files and `.git/info/exclude`); your global `core.excludesFile` is not read, so what only it ignores is observed. Git is asked without `core.fsmonitor`, hooks or `core.excludesFile`, so a repository's configuration cannot name a program to run or another file of rules; if it does not answer within 10 seconds, or fails, the result is `changes unknown`.

**Said once** ([#1583](https://github.com/writfold-dev/writfold/issues/1583)). Two lines are the same from result to result: `not observed: … (ignored by Git)` and, outside the sandbox, `changes not observed outside the work tree: it ran outside the sandbox`. An agent's model reads each in its first `run` result of the session, and again after a change of mode, after a change of the folders the session shows, after a context cut or a rewind, and when the folders named differ. The call's receipt, the journal and your own rows hold what it did not observe every time. Among the changed paths, Git's own files under `.git/` are counted (`and 14 of Git's own files`). What steers Git stays named (`config`, `config.worktree`, `hooks/`, `info/attributes`, `info/exclude`, also under `modules/` and `worktrees/`), as do a branch, a tag and a `HEAD`; a violation names every path.

When the changes of a command cannot be told, its result says `changes unknown:` with the cause, and the session's first such result also the step for it ([#1065](https://github.com/writfold-dev/writfold/issues/1065)):

| cause | `next:` |
|---|---|
| the inventory stopped at 200,000 entries, in the folder that holds most of what it saw | ignore that folder in `.gitignore` if Git should not track it |
| Git did not say what it ignores within 10 s | run the command again |
| Git failed when asked what it ignores | run `git status` to see why |
| an entry could not be read, named with the reason | ignore it if Git should not track it, else make it readable |
| the command was stopped before it finished | see what it changed with `git status` |
| the tree differs from where the last command left it | run the command again |

A `search` that stops at its 200,000 entries or its 20 seconds names the folder it was in.

**What a command's inventory costs** ([#536](https://github.com/writfold-dev/writfold/issues/536), [#955](https://github.com/writfold-dev/writfold/issues/955)). After each command `run` walks the work tree to find what the command changed. A read-only command runs in a tree bound read-only, so when the session has made no write since the last command, the last inventory stands for the tree before it and one walk is taken instead of two (a difference found later is never attributed to the command). Git is asked what it ignores once a command, and again only when a command made a folder. Measured with `measure_the_inventory` (`WRITFOLD_MEASURE_TREE=<tree> cargo test --release -p writfold-agent --bin writfold-agent -- --nocapture measure_the_inventory`) on a generated tree of 305,198 entries, 303,000 of them under ignored `target/` and `node_modules/`, on a machine with a load average of about 5 to 10, median of seven walks:

| | Entries | One walk | Result |
|---|---|---|---|
| nothing left out, stopped at the limit (as before) | 200,000 | 378 ms | `changes unknown` |
| nothing left out, no limit | 305,198 | 568 ms | |
| ignored folders left out | 2,136 | 8 ms | complete |

A read-only command after another now costs one walk and about 7 ms to ask Git, where it cost two walks. A tree with more than 200,000 entries that Git does not ignore still makes the result `unknown`.

**Looking at a page in a headless browser** ([#1317](https://github.com/writfold-dev/writfold/issues/1317)).
This needs no `outside`. One command starts a server and the browser: its
network namespace has a loopback interface, so a port on `127.0.0.1` can be
bound and reached, and nothing else can. Show the browser's folder, by
`[run] tools = ["~/.cache/ms-playwright"]` or by `read` on the call, and give
Chromium `--no-sandbox`:

```sh
python3 -m http.server 8731 --bind 127.0.0.1 --directory _site & server=$!
sleep 1
~/.cache/ms-playwright/chromium_headless_shell-*/*/chrome-headless-shell \
    --no-sandbox --screenshot=/tmp/page.png http://127.0.0.1:8731/
kill $server
```

Write `~` out as your home folder: in a command `HOME` is `/tmp`. Playwright
and Puppeteer look for their browsers under `HOME`, so commands are given
`PLAYWRIGHT_BROWSERS_PATH` or `PUPPETEER_CACHE_DIR` when the cache is shown,
and at the first start in a project (below) one that names either is
offered its cache with the programs. Chromium's own sandbox
cannot run here: it makes new namespaces, which the system-call filter
refuses. So a page that took over the browser would have what the command has:
the tree if it may write, and no network. Look only at pages you would run.
A browser that stops with `No usable sandbox!` gets a note naming
`--no-sandbox`. Lines about a D-Bus socket on standard error are harmless.

**Tool roots** ([#548](https://github.com/writfold-dev/writfold/issues/548)).
The sandbox hides the home folder and fixes `PATH`, so a toolchain installed
under home (`~/.cargo`, nvm, pyenv) cannot be found. `.writfold/harness.toml`
(`schema = "writfold-harness/1"`, under the policy pin) may declare
`[run] tools = ["~/.cargo/bin", ...]` and `env = ["CARGO_HOME", ...]` (lists on
one line; anything else in the file is an error). Each root is bound
read-only at its own path, `PATH` gains each root that is or holds a `bin`,
the named variables pass through, and nothing else of home appears. A change
observed in a root is a violation (`readonly_root_never_written`). A root
that is the home folder, the file system's root or holds the work tree is
refused; `credentials.toml`, `.npmrc`, `.netrc` and `auth.json` inside a
root read as empty; a root with more than 50,000 entries is refused, because
the check for them must see all. A project's list binds nothing until the
operator has accepted those exact bytes: `writfold --kb DIR --run RUN
--accept-tool-roots` shows the resolved list and asks once, and the answer is
kept in `~/.config/writfold/accepted-tool-roots`, keyed by the list's digest,
so a changed list asks again and a repository can never accept for the next
person. Until then each `run` result says so, with the command to accept (not in
open, where no sandbox hides anything).
`~/.config/writfold/harness.toml` holds the operator's own list and needs no
acceptance. A fetch that must write a registry is a request on the reach
ladder, not a tool root.

**A program under home that commands cannot see**
([#956](https://github.com/writfold-dev/writfold/issues/956)). When a command
names a program the sandbox does not have and your own `PATH` finds it under
home, a box names the exact folder and asks whether to show it read-only in
this project, until you remove it. It starts on No; `y` moves to Yes and Enter answers.
Yes is kept in `~/.config/writfold/added-tool-roots`, one line of project and
folder, and counts for the next command with no restart; the repository's
file is not touched and cannot say yes for you. A folder is bound only after
your yes for that folder, and a refused one never
(`native::tool_root`, `Calculus.ToolRoot`). The folder is put on the
sandbox's `PATH`. A program that is a link names every folder on the way.
A program that ends at `PREFIX/bin/NAME` often loads from `PREFIX/lib`, so
the box names that folder too and shows it read-only
([#1062](https://github.com/writfold-dev/writfold/issues/1062)). Only that
folder: not `PREFIX`, not a `lib` that is a link, not the `lib` beside a `bin`
of your home folder itself, and not one that may hold a sign-in, which the box
says it left out. Where `bin` holds a C compiler (`cc`), its `PREFIX/libexec`
and `PREFIX/<cpu>-*-linux-gnu` are named too, without which it cannot link. A
program that is a link into the `lib` beside it, as `npm` is, names that
`lib`. It is not put on `PATH`. When a command fails because a
program could not load a library, the result names the library and the box
asks for the folder, so an earlier yes for `bin` alone is completed.
Long folder names are cut in a box that would not otherwise fit.

**At the first start in a project**
([#1062](https://github.com/writfold-dev/writfold/issues/1062)) one box asks
for everything at once. The folders are looked at while the session opens, and
the box takes the prompt's place once the look is done and nothing else holds
it: no request, no other box and nothing typed. The programs are chosen by
the project's own files (`Cargo.toml`, `package.json`, `pyproject.toml`,
`requirements.txt`, `.venv`; `rg`, `gh` and `writfold` always), looked for on
your `PATH` and never run. The box names each program's folder and every
folder a yes would show, and it starts on No; `y` moves to Yes, which waits
until the last row was on the screen, and Enter answers. Anything else typed
puts it back on No and nothing answers until ↑ or ↓, so that a prompt typed
into the box grants nothing. A yes is kept as
above. A no is kept too, in `~/.config/writfold/refused-tool-roots`: delete
its lines to be asked again. `esc` keeps nothing, so the next start asks. A
later start asks only about a folder never answered, for example after your
tool manager moved a program. With `--prompt` or a script nothing is asked or
added. npm keeps itself in `lib/node_modules/npm`, beside an `.npmrc` of its
own, and a folder with such a file is never shown: the box names the parts npm
runs from there (`bin`, `lib`, `node_modules`, `index.js`, `package.json`), so
neither that `.npmrc` nor the rest of `lib` becomes readable. A `node` that loads libraries from its own
`lib` is named library by library when that `lib` holds such a file: each name
the program's headers ask for, followed through each library, and read without
running it. A library that is a link out of its folder, or is no library, is
not named: the box says that the `lib` is left out, and names that library and
the reason. A yes is to the name and to the library file beside it that the
name leads to. It is kept with that file: a name that later leads elsewhere is
not shown, a command's result says so, and the next start asks again. An
update with a new library name or a new folder is asked about at the next
start. The question asked in the middle of a session is short: for libraries it
gives their number and their folder, not their names. A command gets by a name what your shell gets:
the sandbox's `PATH` keeps your order, and it has the folder links the shown
programs go through, such as a tool manager's `current`. A link shows nothing
that was not already shown. Where yours is not shown and another of that name
is, the result says which one the command got. A yes looks at each folder
again and names any it does not show. A folder that may not be shown is noted
in `~/.config/writfold/left-tool-roots` and not walked again until the folder
itself changes; delete its line to have it looked at anew. Where your `rustc`
or `cargo` is rustup's, `settings.toml` and the toolchain the project names
are among the folders, and `RUSTUP_HOME` is set; `CARGO_HOME` is set when the
registry is shown.

**The cargo registry.** `~/.cargo` is never shown: it holds `credentials.toml`,
`credentials` and `config.toml`, each of which can hold a token. What can be
shown is its `registry/index` and `registry/cache`, read-only, and then
`CARGO_HOME` points there: in the sandbox that is an empty folder where cargo
takes its lock and unpacks crates, so a command unpacks them again each time
and nothing of yours is written. All of both folders is shown, not only what
the `Cargo.lock` needs; an index names the registries you use. Git
dependencies and a `[source]` replacement of your own cargo config do not
work there, and the result says so.
Your home folder, a folder that holds it or the work tree, and one that holds
a sign-in are never offered. The sign-in places are the ones a session
approval for folders reads, with what you added in `[run] signin`; for a root
all of `~/.config` counts too, and so does a folder that would hold one that
is not there yet, or one with a credential file in it. A kept folder that has since
become one of these, or a link elsewhere, is not bound. Each folder is asked
once in a session, and "not now" holds until it ends. With `--once` or in a
script nothing is asked or written. The program found is looked at, never
run. To take a folder back, delete its line. A folder shown this way has no
sign-in: when `gh`, `cargo`, `rustc` or `rustup` run from a shown folder and
fail, the result says so and names the variable that points them elsewhere.

The tree is inventoried before and after; what changed is listed and
attributed by the proved `native::run::attribute`, and a change a contained
call had no right to make is a violation. A change its sandbox rules out (any
change, for a contained command that may write nowhere; `.git`, `.writfold/`
and the KB as the sandbox bound them, for one that may) is someone else's: it
is listed on its own line, `meanwhile 1 path changed that this command could
not write: src/lib.rs`, is no error and is not counted or credited to the
call. Where the sandbox does not guard a place the call may not change (a
nested repository's `.git`, a `.writfold/` that was not there when it
started, a folder it asked to write without asking to write the tree), a
change there is still the command's (`native::run::could`,
[#954](https://github.com/writfold-dev/writfold/issues/954)). A command that outlives its time is
stopped with every descendant and returns an error. The call returns then,
or when the operator stops it, within two seconds more
([#1206](https://github.com/writfold-dev/writfold/issues/1206)): if a process
left the command's group and keeps its output open, the result says output may
be missing and gives that process's number. What an ended command left in its
group is stopped two seconds after it. A command's exit is
never a gate result: gates run with `kb gate run`, which Core records.

### Background tasks

When `[tasks] on = true` is set in the operator's `harness.toml` (off by default
in `v0.6.0-dev.92`), `run` accepts `"background": true` (and `"wake": true` on
the main agent) and the `task` tool is offered:

- **Starting a task:** `run COMMAND {"background": true, "why": "…"}` returns a
  task number at once. `"timeout_s"` with `"background": true` is refused. The
  work tree is read-only to a contained task; up to 16 top-level folders Git
  ignores are writable when `"write": true` is granted, so concurrent
  attribution stays intact. `"outside": true` with `"background": true` is
  refused outside `open` mode (use `"read"` for a sign-in folder, `[run] env`,
  or a foreground `run` with `"timeout_s"`).
- **In `open` mode** a task runs uncontained and its process group is ended at
  every stop or session end (a program that leaves its own process group is not
  ended).
- **Inspecting, waiting, and stopping:** `task {"id": N, "do": "read" | "wait" | "stop"}`
  reads new output, waits for new output or process exit (`"until": "end"` waits
  for exit rather than a line), or stops the task's process group. `read task:N`
  reads retained output (covered as `unknown` while the task still runs).
- **Esc and limits:** `Esc` ends the turn, its active calls, and children (and
  each child's tasks with the child), but leaves the main agent's background
  tasks running and suppresses further wakes until the next operator prompt.
  Limits (`session = 4`, `agent = 2`, `hours = 8`, `wake = true`, `wakes = 3`
  up to 12) can only be lowered or turned off by a project `harness.toml`.

### Waiting for an outside job

To keep a turn from ending before an end you can check with a command, see
[A stated end holds the turn](recipes/held-end.md).

With `[tasks] on = true`, the main agent can start a watcher in the background
with `"wake": true`:

```
run gh pr checks 41 --watch {"network": true, "background": true, "wake": true, "why": "watch PR 41 checks"}
```

When the watcher ends and the session is idle, Writfold starts a turn with the
task's end note (waits started in an operator's turn are uncounted; chained
waits started in woken turns stop after `[tasks] wakes`, default 3). To wait
for all jobs or the first of several, combine them in the shell (e.g.
`cmd1 & cmd2 & wait` for all, or polling/subshells for any).

Without `[tasks] on = true`, wait in the foreground with `timeout_s`:

```
run gh pr checks 41 --watch {"network": true, "timeout_s": 3600, "why": "…"}
```

The working line shows the command and how long it has run, no request is made
to the model meanwhile, and Esc stops it. 3600 seconds is the most one call
gets; a longer job needs the call again.

- **In `open`** the command runs as you, with your sign-ins, unless your files
  keep it in the sandbox.
- **In the other modes** the network is asked for, and the home folder is empty
  in the sandbox, so `gh` finds no sign-in there. Pass the sign-in folder in
  `"read"`, pass credentials via `[run] env`, or run in the foreground with
  `"outside": true` when it asks.
- **`gh pr checks --watch` exits 1** for three distinct reasons: a check failed,
  the connection/API call failed, or no check has been reported yet (such as
  right after a push). The agent should read its output, not only its exit.

## Work folders

A work folder is a second folder the session treats as its work tree: a sibling
repository or a linked worktree that the task also changes
([#1293](https://github.com/writfold-dev/writfold/issues/1293),
[RFC](../rfcs/2026-12-24-approval-modes.md)). There are three ways to add one:

- `writfold --work DIR` when the session starts; give it more than once for
  more folders;
- `/work DIR` in the composer;
- **Work in this folder** in the box of a command that asks to write a folder.
  A yes without the tick writes it for that one command, as before.

The path is kept with every link followed. A work folder is never your home
folder or a folder that holds it, never a folder that holds the work tree,
never a place that may hold a sign-in, and never a tool root or a folder that
holds one. It is never a `.git`, a `.writfold/`, a Git directory under another
name (a bare repository, a linked worktree's own) or the KB, and never lies in
one. A project file cannot name one, and no call of a model adds one without
your answer.

From then on the folder is treated as the tree is. `read`, `edit` and `search`
take full paths in it. A command reads it, writes it when the command may
write, and is asked no `why` for it; what changed there is listed by full path
and attributed like a change in the tree. Its `.git`, `.writfold/` and, for a
linked worktree, its Git directories are read-only.

At session start a remote whose address holds a credential is named, from the repository's configuration and the files it includes. Folders you approved beyond the work tree and its Git directories are not looked at for this warning.

The same holds for every repository inside the folder: its `.git`, `.writfold/`
and a bare repository are read-only, since their hooks and configuration name
programs your own `git` would run. The box says how many there are. They are
found by the listing the folder's changes are read from, so inside a folder
Git ignores only that folder and its direct children are looked at: a
repository deeper in a build folder is not found. A folder with more entries
than that listing takes (200,000 outside what Git ignores) may be written by a
yes for one command, and is not a work folder. A repository a command itself
creates is read-only from the next command on. `commit` takes full paths
of one work folder at a time and commits in that folder's repository; "this
branch" holds commits on that branch of that repository. A child works in a
work folder itself, not in a copy of it, also a child that has a tree of its
own: with write it changes the folder directly, and a commit it may make there lands on the
branch that is checked out in it. A child without write writes nothing there.

`/work` lists the folders and `/work drop N` ends one; its files stay as they
are. The status line shows `+N folders`. The folders are in the session's
journal: a resume keeps them. A folder that is gone, now leads elsewhere or
may no longer be one is dropped, at a resume or before the next command, with
a line that says so; the command still runs. Rewind takes back the conversation, not
files, and leaves the folders as they are.

## The web

`web` fetches one page by its URL. You are asked about a site the first time,
and a yes can keep it. Your list is in your own file,
`~/.config/writfold/harness.toml`:

```toml
schema = "writfold-harness/1"

[web]
allow = ["https://docs.rs", "https://buck2.build"]
```

The `schema` line is needed once in the file. The next session reads the list.

**An entry is one origin**: the scheme, the host and, if it is not the usual
one, the port. No path, no wildcard. `https://docs.rs` does not cover
`https://static.docs.rs`.

### The box

The box shows the whole URL and its origin, says that the request leaves this
machine and that the page is untrusted text from the site, and nothing is sent
before you answer. A yes is for this once. Two rows widen it:

- **This site** holds the origin until the session ends.
- **Keep this site** also writes it into `allow` in your own file. Your
  comments and the order stay. If the file cannot be written, a line says why
  and the answer counts for the session.

### When you are not asked

| | confirm, auto, flow | open |
|---|---|---|
| A public site on your list | asked, or held with `web = "held"` | held |
| A public site on no list | asked | held |
| `localhost` or a private address, in your own file | held | held |
| `localhost` or a private address, on no list | asked, and a yes can be for the session | held |
| Another name that is or resolves to this machine or a private network; a link-local or metadata address | asked every time, listed or not | held |
| Left out by the project's list | refused | refused |
| `web = "off"`, or a rule that denies | refused | refused |

`[effects] web = "held"` in your file does not hold a site that is on no list.
A refusal ends with a `next:` line: the file and the lines to write, or the
project's file when that is what refuses. A headless run cannot ask, so there
only your own list counts: a local server it needs is listed there as
`localhost` or as its private address, and the refusal says so.

**This machine and private networks** are `localhost`, a name without a dot,
`.local` and `.internal`, and the loopback, private and link-local addresses,
the ones a NAT64 prefix (`64:ff9b::/96`, `64:ff9b:1::/48`) carries included.
The kind of an address is read from the URL as written and from what its host
resolves to when the call is judged. The box of such a name lists the
addresses, and a yes is for those: the fetch connects to them and to no other.
In every mode a private address is connected to only at the host the call
named or at one your list holds, so outside open a name that answers
differently by then is not fetched.

Your list holds, and a yes for the session covers, only an address written as
one: `localhost`, a name under `.localhost`, or a loopback or private address,
for that scheme, host and port. A name that only resolves there, the
link-local addresses (`169.254.0.0/16`, `fe80::/10`) and the addresses where
a cloud machine reads its credentials are asked about every time. A project's
file holds nothing here either. For a server of your own under such a name
(`host.docker.internal`, `printer.local`), write its address itself in your
own file and fetch that.
This is the `web` tool alone: a command you give the network reaches what
your machine reaches, these addresses too.

**A project can only remove.** `.writfold/harness.toml` may hold `[only]`
with `web:<origin>` entries; the session then has no web but the origins it
names. It adds none to your list.

**A redirect to another origin is a new question.** It is not followed: the
result names the address, and fetching it is a new call, judged as above. A
redirect to a site your list holds is followed. In open, which asks
nothing, so is one to a public site that the project does not leave out. In
no mode is a redirect followed to an address of this machine or of a private
network that is on no list: there the page chose the address, not the model.

**Children** have no web unless their profile or spawn lists `web`, `fetch`
or `network`. A child that may not ask you is refused an origin on no list,
except in open.

### What is sent and what is kept

- **Sent:** a `GET` of the URL and of the site's `robots.txt`, which is
  obeyed, with the user agent `writfold-crawl/VERSION`. No cookie, no
  credential and no header the model chose; a URL with a credential in it is
  refused. The URL itself leaves this machine, so read it in the box. A page
  may be at most 5 MiB and take 30 seconds.
- **What comes back** is the page's text, marked as untrusted data, and up to
  50 of its links. Reading a link is a new call, judged the same way.
- **Kept:** a snapshot of the page under `writfold/web` in the repository's
  Git directory, with a citation the model can quote. With exactly one
  attached [store](stores.md) cloned on this machine, the copy is committed
  there instead, and never pushed. Only **Keep this site** changes your file.

## Committing

A contained command cannot write `.git`, so `git add` and `git commit` in `run` are refused before anyone is asked. The model calls `commit` instead ([#853](https://github.com/writfold-dev/writfold/issues/853), [RFC](../rfcs/2026-12-22-commit-from-the-session.md)): `message`, `paths` (files or folders of the work tree, or full paths in one [work folder](#work-folders); a folder means every change under it) and, optionally, `branch`, a new branch made at `HEAD` and switched to first. There is no amend, rebase, reset or push.

The host plans the commit when the call arrives: each file with its added and removed lines, the branch, the parent and the hooks that exist. The call is judged at the `publish` site as the command `git commit`, so a guard rule or a `guard.toml` route written for `git commit` judges it too. Then the `commit` scope applies: `ask` by default, held under `[hold]` only in your own harness file, `[never]` or `[ask]` in a project's; confirm mode asks. The box shows the message whole, the files, the parent and the hooks. It starts on No. In `auto` the box has "This branch" ticked: a yes holds new commits on that branch until the session ends, and `space` unticks it for this commit alone. Another branch, a renamed one, a detached `HEAD` and a call that makes a branch are asked, and so is `git commit --amend` or a rebase typed into `run`, which no branch's yes reads. The tick is not offered where a file says `ask` of commits, where a rule asks, or in `confirm`, which asks every commit and reads no earlier yes. Whether a commit may be made is Core's proved `native::commit::admit`; what Git then does is tested, not proved.

**From a child's own tree** ([#1440](https://github.com/writfold-dev/writfold/issues/1440)). Such a tree stands on a commit of your uncommitted and untracked files, which is for the child to see and is not to be pushed. A `commit` there with a new branch is made on your own commit, with what the child changed and nothing else; a file that both of you changed is not committed. A tree whose commit was not adopted is kept, and `writfold trees list`, `show`, `rm` and `prune` look after what is kept.

On yes the host runs Git as you, outside the sandbox: `git switch -c` when asked, `git add` and `git commit` for the files shown, each with no hook, no file system monitor, no terminal prompt and a 60 second bound, and an environment that holds nothing of the session's. Hooks set in Git's configuration (`hook.NAME.command`, Git 2.54 and newer) are switched off by name and listed as not run. `git` is found on your `PATH` in a folder no command of the session can write: relative and empty entries and folders inside the repository are left out, also for the programs Git starts. A Git that runs too long is asked to end, so it removes its lock files, and killed five seconds later. A repository inside the work tree, a submodule too, is never looked into and never committed: move a submodule's pointer yourself. What you had staged for other paths stays staged. Nothing is committed when:

- `HEAD`, the branch or the files changed since the box was shown;
- a filter, merge, diff or signing program that your Git configuration names lies inside the work tree, or Git reads configuration from a file there, because it would run outside the sandbox (in `open` it can run as it is, see [Writfold's own Git calls](#writfolds-own-git-calls));
- a path is outside the work tree, or in `.git`, `.writfold/` or the KB.

The result names the commit, its files and the hooks that did not run. It is `complete` only when the commit holds exactly the files that were shown. In a linked worktree the commit lands on that worktree's branch.

## Writfold's own Git calls

Every Git that Writfold starts, from `writfold kb`, a guard's hook or the harness, is started by one function and passes the same settings ([#1440](https://github.com/writfold-dev/writfold/issues/1440)): no file system monitor, no hook, no pager, no terminal prompt, no submodule looked into, and a subcommand held to what the call does, so a call that reads cannot write. Of your `GIT_` variables it keeps these and clears the others: the author's and committer's names and dates, `GIT_CONFIG_GLOBAL`, `GIT_CONFIG_SYSTEM`, `GIT_CONFIG_NOSYSTEM`, `GIT_ASKPASS`, `GIT_SSH`, `GIT_SSH_COMMAND`, `GIT_SSH_VARIANT`, `GIT_PROXY_COMMAND`, the `GIT_SSL_` certificate and key variables, `GIT_LFS_SKIP_SMUDGE` and `GIT_CEILING_DIRECTORIES`. Where code is hashed, compared or committed, your filters run; a filter whose program is a file inside the work tree refuses the call, and the refusal names the next step. In `open`, as long as no command of the session ran in the sandbox with the work tree or a folder to write, and no child was started without every right, the harness's own Git calls run your filters as configured, wherever their programs lie. `open` takes the work tree as it finds it, also what another session's commands wrote there. The `kb` verbs still refuse such a filter. A filter whose program, or the file its shell or interpreter reads, holds `$` or a backtick (a leading `$HOME` or `~` aside) is refused as one that cannot be read. Outside `open`, where a configured program is a Python run with `-m` or `-c`, Writfold sets `PYTHONSAFEPATH=1` for that Git call; every program the call starts sees it, so a second filter that is a Python script no longer imports from its own folder. The KB's own reads [run none](kb-layout.md#git-filters-and-line-ends).

No Git start of Writfold's looks into a submodule, so `commit` does not take one. A child's own tree does not take a repository that is new in the tree, nor a submodule's folder that holds files and no checkout of the repository's own. It says which, as the tree is made and in the child's report, and a tree that holds such files is kept, with its path in the report. Settings you give Git through `GIT_CONFIG_COUNT` pairs or `GIT_CONFIG_PARAMETERS` (a `safe.directory`, say) are cleared with the other variables: put them in a Git configuration file. A repository's `.lfsconfig` is read by `git-lfs` itself, and Writfold does not check it.

When the own configuration of a repository a session starts on (the work tree's, the KB's or a work folder's) names programs, the session starts with one line that names the keys, never their values. A folder added later with `/work` is not looked at. It says nothing for Git LFS as `git lfs install` writes it. Nothing is refused and nothing is asked.

## Worktrees

`git worktree add` in `run` is refused before anyone is asked. The model calls
`worktree` instead ([#1294](https://github.com/writfold-dev/writfold/issues/1294),
[RFC](../rfcs/2026-12-24-approval-modes.md)): `branch`, a new branch; `path`, a
new folder beside the repository (`../NAME`, or a full path); optionally `base`,
a commit or a ref that is here (`HEAD` when left out), and `repository`, the full
path of a [work folder](#work-folders) (left out, the work tree's repository).

The box shows the repository, the branch, the base, the path and the hooks that
will not run. It starts on No and has no answer for the session: every worktree
is asked. A yes makes the worktree and makes the new folder a work folder, so
`read`, `edit`, `run` and `commit` work in it by full paths with no further
question about the folder. In `open` mode nothing is asked, and a
`git worktree add` typed into `run` is not refused. The host runs `git worktree add` as you, with no hook and no file system monitor, and fetches nothing. A second later it refreshes the new tree's index once, so that a status there does not read every file again.

To remove a linked worktree when its work is settled, call `worktree` with `path` and `remove: true` ([#1738](https://github.com/writfold-dev/writfold/issues/1738)). The host refuses to remove the main worktree, any path that is not a linked worktree of the repository, or any worktree with uncommitted changes or untracked non-ignored files. The branch itself stays intact.

## Merging local branches and adopting child work

`merge` ([#1738](https://github.com/writfold-dev/writfold/issues/1738)) integrates local Git work with every hook off and without rewriting history or fetching from a remote. It takes `how`:

- `how: "forward"` fast-forwards the checked-out branch to `from` (or `to`) when the current tip is an ancestor and no dirty file stands in the way, advancing the ref atomically with `git update-ref` pinned to the planned old tip.
- `how: "merge"` performs a conflict-free merge: the host computes the merged tree off-ref (`git merge-tree --write-tree`), builds the planned merge commit off-ref (`git commit-tree`) so its SHA is recorded in the session journal before any ref moves, updates the tree, and moves the ref atomically with `git update-ref` pinned to the old tip. Any conflict or moved tip is refused with the conflicting files named and nothing changed.
- `how: "adopt"` adopts a finished child's sealed worktree changes into the parent tree under the same preimage checks as `adopt`.
- `from: "change:N"` (or `how: "change"`, [#1865](https://github.com/writfold-dev/writfold/issues/1865)) takes a `compose`-proposed change whole as one `change`. Before writing a single byte, it verifies every edited file's preimage digest and every read-only file's digest recorded by the script via `admit_cell`; if any file has moved, the entire change is refused and the moved file is named. In a mode that asks for tree edits, the confirmation box lists the exact files and place counts and toggles the full diff with `d`; in modes that ask nothing for tree edits, no box opens. Preimages are recorded in the session `/undo` store so `/undo` takes back everything written (including partial writes if stopped between two files, which are reported identically to multi-file `change`), and `change:N` is marked consumed once applied.

## Undoing file changes (`/undo`)

Before every `edit` write (`replace`, `create`, `write`, `delete`, `move`, or `changes`), the harness preserves each modified file's preimage in a session-local store under `<git-dir>/writfold/undo/<session>/` ([#1739](https://github.com/writfold-dev/writfold/issues/1739)). It uses a zero-copy hard link when on the same filesystem and falls back to a copy capped at 64 MiB per session (evicting oldest copies first); preimages stay on this machine and are never committed or sent with a run.

Type `/undo` (or `/undo N` for a specific call number) in the composer—or let a model call `edit {"undo": N}` for a call of its own—to undo the change as a compare-and-swap change admitted through `admit_cell`. If any file in the change was modified afterwards, the undo is refused whole and names the moved file. Commands (`run`) keep no preimage and emits (`push`, `publish`) leave the machine, so neither can be undone.

No box is shown, and nothing is made, when:

- the path exists, or is not beside the repository;
- the branch exists or its name is not one Git takes;
- the base is not a commit that is here;
- the repository is not that of the work tree or of a work folder;
- the Git configuration names a program that lies in the work tree, or one by a
  relative path that the new folder would take from the base;
- the new folder could not be a work folder, or the agent may not write.

A rule for `git worktree add` judges the tool too, and `folders = "off"` or
`change = "off"` in a harness file turns it off.

## The journal and resume

Every session keeps a journal (#470): one JSON line per event the engine
applied and, before each call runs, an intent line, written and synced
first. It lives in the private Git directory of the repository that holds
the KB, `<KB repository>/.git/writfold/journal/session-<id>.jsonl`, outside
every tracked root, and is never shared. With one KB for several projects,
their sessions are in that one folder; each journal's first line names its
work tree, and `/resume` lists only the sessions of the tree it is run in.

The `session_start` line, written each time a session is opened, and each
`resumed` line name the build that wrote them: `version`, and for a released build `commit`
([#1587](https://github.com/writfold-dev/writfold/issues/1587)). Nothing in a
session depends on them. The list of sessions shows the version that wrote a
session last, `writfold sessions count` every version it finds, and both say
`version not recorded` for a journal from before. A `given` line holds what
the model was told for a call where no other line does: why a call was
refused, that it was stopped, the report a child returned.

- A call runs only after its intent is durable. If any journal write
  fails, the journal is incomplete for the rest of the session and no
  further call runs; each one returns `not run: its intent could not be
  journaled`.
- Starting a session with the ID of one that has a journal resumes it: the
  events are replayed through the engine, which runs nothing, the
  transcript is shown again, and the model gets its conversation back, so
  the next request is the one the live session would have sent. A call with an intent and no return prints
  `uncertain: call N TOOL SUBJECT may have taken effect; it is not run
  again`, or, when it could not have changed anything,
  `stopped: call N TOOL SUBJECT could not write, only its output is
  unknown; it is not run again`. A turn left in progress is closed by an interrupt. To try an
  uncertain call again, ask again: that is a new call.
- A last line cut short by a crash is left out and said so. A damaged
  line anywhere else refuses the start: the history is unknown.

### Attempts at a gate, counted outside the process

Core, not the session, counts gate attempts (#456). `kb gate run` appends
an `attempt` line to `.git/writfold/attempts/<run>.jsonl` before it runs
the command, tagged with the call that asked (`<session>:<call>`) and
naming the receipt it will file, and closes the line with the filing. Each
line is one `O_APPEND` write under 4 KiB beginning with a newline, so the
CLI and an agent running at once never interleave a line and a fragment a
killed writer left never glues to the next. A line that cannot be read, a
cut last line included, counts as an attempt still open, never as clean.
A run that ends by an error in the process closes its own attempt, as the
receipt it filed or as failed; only a killed process leaves one open. The `writfold` CLI and Core never read the ledger for anything but this.

- **Resume reconciles, and runs nothing.** A call left uncertain whose
  one tagged attempt filed a receipt that exists, with every ledger line
  readable, prints `reconciled: call N filed RECEIPT; it is not run
  again`, closes the attempt in the ledger and adds a `reconciled` line to
  the journal. The model is told with its next request, in a row of its own
  after the conversation: the call that was told as interrupted did take
  effect, and which receipt it filed
  ([#1541](https://github.com/writfold-dev/writfold/issues/1541)). It is told
  once, and what was sent before is sent again unchanged; a child's report
  manifest keeps its count. Any other uncertain call stays uncertain (`found` and
  `close` in `native::attempt`, `spec/HarnessGate.tla`).
- **What a resume reconciled stays reconciled** (#1539). Every reader of
  the journal takes the `reconciled` line as the end of that call's
  uncertainty: a later resume does not name the call again and does not ask
  the ledger, the list of sessions and `/status` do not count it, and the
  call's block reads `interrupted · its gate filed RECEIPT` with the
  receipt the first reconciliation named. A call no resume could reconcile
  is said as uncertain at every resume and stays counted in the list of
  sessions until you clear it with `/settle`.
  The model is still told that the call is uncertain, and the manifest of
  a child's report (`uncertain=N`) counts what the model was told, so it
  counts a reconciled call too.
- **Continuation is off while attempts do not reconcile.** An attempt of
  this session that is open and whose call is not running, a ledger line
  that cannot be read, fewer attempts than the journal says filed, or no
  ledger at all while the journal records a gate call (a repository that
  predates the ledger is clean until a gate is called) turns it off
  (`may_continue`). Calls that write, run, gate, publish or spawn are then
  refused with `not run: attempts do not reconcile: ...; next: ...`;
  reads, searches, read-only `kb` verbs and `ask` still work.
- **A call that a kill cut is cut, not running** (#1542). A gate call with
  no return whose intent lies before the journal's last resume was running
  in a process that is gone: its open attempt holds the session, and so
  does a ledger that no longer holds it. A call with no return after the
  last resume may still be running and holds nothing. Stopping a gate
  with `esc`, and a session that a signal ends, close the attempt
  themselves; only a process that died at once leaves one open.
- **The operator's way out.** When there is an operator, the refusal also
  raises a request in the decision box: the reason, the open attempt with
  its call and whether its receipt was found, with the answers `reconcile
  to FILE` (only where exactly one receipt was found), `abandon the
  attempt` (recorded as failed, closing the line), `forget the unreadable
  lines`, `accept the gap` or `leave it open`. Nothing is ever run again
  for it. `reconcile to FILE` and `abandon the attempt` end the call's
  uncertainty for good and at once: after Core's ledger the journal gets
  its own line (`reconciled`, or `{"abandoned": {"call": N}}`), the call
  leaves the count of uncertain calls, and no later resume names it. An
  answer that reached the ledger and not the journal, before a kill, is
  read from the ledger at the next resume (`abandoned: call N had its
  attempt recorded as failed; it is not run again`). `forget the
  unreadable lines` and `accept the gap` let the session go on and learn
  nothing about a call: it stays uncertain.
- **`/settle` answers whatever holds the session** (#1555), whether or not
  a call was refused, in every mode. It raises one box at a time, the
  oldest first: for an open attempt the box above; for an uncertain call
  that no attempt holds, a box that names the call, with `clear it` (you
  have looked at what it may have changed; it no longer counts, and nothing
  is run) or `leave it open`. Clearing writes its own journal line, with who
  answered (`{"cleared": {"call": N, "by": "operator"}}`), so no later
  resume counts the call again; it closes no attempt. It waits for a turn
  to end. `/status` lists what holds the session.
- **With no operator** the refusal names the one step: open the session
  at a terminal and answer the request there, with the exact command
  (`writfold --resume SESSION`, then `/settle`). There is no verb for it: one that an
  agent can type would let it answer for the person.
- **In `open` it is said, not refused.** What one yes of yours would let
  pass is not held there: the first call that would have been refused
  runs, and one quiet line says what happened (`call 1 (gate quick) was
  cut off and nobody knows how it ended; open went on; /settle answers it`); the later ones
  run without it. No box is drawn, the ledger and the journal
  are as they were, and the call stays uncertain. The other modes refuse
  as above.

## The trailer

Every result ends with one line the host writes after the tool returned:

```
# coverage=complete|partial left=N|unknown source=SOURCE record=RECORD
```

| Field | Means |
|---|---|
| `coverage=complete` | the result is the whole subject: every line of the file (`read`), every file under the searched root with nothing skipped or cut (`search`), or Core's own `coverage=complete` (`kb`) |
| `coverage=partial left=N` | a part of the file; `N` lines were left out. A range never claims the whole file. For `search`, `N` is the files skipped (too large, not text, unreadable, ignored) plus the matches cut, counted by reason in the result's own `# searched …` line |
| `coverage=unknown` | the result is not exactly the selected bytes (a file that is not UTF-8), Core's answer was partial or missing required information (exit 2), or the call failed |
| `source=` | `path@COMMIT#La-Lb` for a read of a clean tracked file, `path@worktree#La-Lb` when the file differs from the commit, is untracked or is ignored; `ROOT@COMMIT` or `ROOT@worktree` for a `search`, naming the root searched; `kb:VERB` for a `kb` call; `none` |
| `record=` | the ledger line written for the call (`ledger:SESSION#N`); a tool cannot supply it |

**Line numbers** ([#968](https://github.com/writfold-dev/writfold/issues/968)). Each line of a `read` result stands after its number and `│`, right-aligned to the last number shown, so a line can be cited or quoted without a second search. The gutter is the host's and not the file's: the receipt, the digest and what counts as read are over the file's bytes, and `edit`'s `before` takes the text without it. A `before` in which every line has a gutter, and which the file does not hold, is refused with that step; it is never stripped in silence. `"plain": true` returns the bytes as they are. A retained result (`read result:<call>`) is numbered like a file; a child's transcript (`read agent:<id>`) and a skill's text are not.

A `read` range that is not one (`9-5`, `L0`, words) or that starts after the file's last line is refused with a `next:` line naming the lines the file has; it is never read as the whole file. A `kb` line is split into words at blanks, with text in single or double quotes kept as one word (`kb find "timeout default"`); a quote left open is refused.

What `read` may claim is the proved `native::receipt::cover` over the proved byte `extent`. A read whose coverage is unknown, or that failed, is recorded as a plain tool call and never meets a `saw:` requirement (`native::receipt::saw`).

## The `ask` tool

The model puts one question to the operator with `ask`: a question of at most 300 characters and two to four options, each with a label (distinct, at most 60 characters) and a line of at most 160 saying what it means. `many` lets the operator pick several; `typed` (on by default) adds a last row where an answer is typed. A call outside those bounds is refused whole and never repaired (the proved `native::asked::shape`).

The call is judged at `pre-tool` like any other, so a rule can deny it. When it passes, the question joins the operator's queue behind any other request and is shown in the [decision box](#the-decision-box). The answer is the call's result:

```
answered by the operator: 2. 5 ms, and 50 ms in tests
# answered=operator choice=2/3 source=operator:ask#3
```

A typed answer is given whole, marked `answered by the operator, who wrote:`. Esc dismisses the question: the result is `unanswered: dismissed by the operator`, and the model decides again; it is not an interrupt. With no operator the result is `unanswered: no operator`. Only a choice that was offered is recorded (the proved `native::asked::pick_ok`, `count_ok` and `typed_ok`): an option past the last, an empty choice, several where one was asked, or typing where it was not offered change nothing. A resumed session asks nothing again.

## Drafting a report

When a Writfold tool does something its description does not allow, the model, or a child of it, calls `report` with `about`, `kind` (`bug`, `refusal`, `friction` or `docs`), `title`, `expected`, `got` and optionally `repro` ([#889](https://github.com/writfold-dev/writfold/issues/889), [RFC](../rfcs/2026-12-22-agent-reports.md)). The call keeps the draft that [`kb report draft`](feeding-back.md#reports-about-writfold-itself) keeps: redacted, one file in the KB's private Git directory, a second sighting of the same fault added to its count. Nothing is sent, and the block says so: `kept on this machine, not sent`.

It is judged at `pre-tool` like any call, so a guard rule with `tools = ["report"]` can deny it, and it does not ask in either mode: the host writes one file outside the work tree. A session and its children make at most five new drafts; the sixth is refused. When drafts wait for you, a session says how many as it starts and as it ends. A KB with `draft = false` in `.writfold/reports.toml` refuses the call.

The host drafts one itself for a fault it sees without a model: a panic, and a journal that cannot be written ([#891](https://github.com/writfold-dev/writfold/issues/891)). Such a draft holds a tool's name or `harness`, the class of fault, the source file and line in Writfold, the version and the platform, and no message, argument or path of yours. It does not count in the model's five, `kb reports` marks it `host`, and a journal fault shows a `Report(drafted …)` block. A release build ends on a panic, so that draft is made as it ends, and the next session says it waits.

## Reviewing a draft

`/reports` lists the drafts of this KB under the prompt, newest first ([#890](https://github.com/writfold-dev/writfold/issues/890)). One that was sent, is on the tracker already or was dropped is an off row that says so. Enter opens the box of the others; `/reports ID` does it without the list.

The box shows the title and the body line for line as they would be posted, then how they would be sent. A line wider than the box goes on in a row marked `┆`, and `Ctrl+O` shows the same text in the pager. A body taller than the screen is read with `↓`, and posting waits for its last row. The box starts on **No, keep the draft**: `n` and Esc keep it, `y` and `1` only move to the first option, and Enter posts. **No, and drop the draft** drops it. **No, and edit it first** opens `$VISUAL` or `$EDITOR` on the title, expected, got and repro; on return they are redacted again and the box shows the new text. An editor that fails, or a file whose headings were changed, leaves the draft as it was. A draft whose fault is not Writfold's has no first option, and the box says where it belongs. A request from the agent comes first, and the box returns after it.

**Posting** ([#890](https://github.com/writfold-dev/writfold/issues/890)) is the one way a draft leaves the machine, and only the box does it: no tool sends, and a `run` of `gh issue create` is asked as any network command is. It waits until no turn runs. The send is judged at the guard as `publish` with the subject `report ID`, so a rule with `tools = ["publish"]` refuses it. Then it is written to the session's journal and the tracker's issues are searched for the fingerprint, open and closed; nothing else of the draft is sent in that search, and a hit counts only when its body holds the fingerprint. A match marks the draft `known` and posts nothing. Otherwise the draft is marked `sending` and `gh issue create` runs, as you, outside the sandbox, with the title, the label `agent-report` and the bytes you approved on its standard input. Every call names `github.com`, and `GH_HOST` and `GH_REPO` are not handed on. The issue is read back; the block gives its address. If it does not read as what you approved, the block says so: compare it with `writfold kb reports show ID --posted`, then edit or close it on GitHub.

A send that may have reached GitHub is never told as nothing posted. Only a `gh` that was not found, did not start or is not signed in puts the draft back; a timeout, a failed exit or no printed address leaves it `sending`, listed `not confirmed`. Opening such a draft posts nothing: it reads the address `gh` printed, or with none lists the newest issues and looks for the fingerprint. The draft is then `sent`, or waits again, or says `not found yet` and stays `sending` when the tracker cannot be read. An issue that was deleted can never be read: say what you know with `writfold kb reports sent ID --ref URL`.

Without `gh`, or with `gh` not signed in (the box asks `gh` on this machine), option 1 reads **Open it in the browser, filled in**: you get the tracker's new-issue address with the title and body in it, and the draft is marked `opened`. Past 8,000 bytes the address holds the title alone, and the block says where to copy the text from.

### How much you are asked

The `report` scope says it ([#892](https://github.com/writfold-dev/writfold/issues/892), [#1354](https://github.com/writfold-dev/writfold/issues/1354)), and `/status` shows it:

- **`[ask]`**, the default: drafts are written, and each send is yours, in the box.
- **`[hold]`**: a draft the session makes is posted once no turn runs, with no box. A filter that knows shapes and names, not meanings, is all that read it: a private word it does not know is published. Only a draft of a fault that is Writfold's, with no hit on your deny list and no secret replaced, goes; the block prints the whole text and ends `held by your file`. A draft with a hit or a replaced secret waits for you, and the block says why. Drafts of earlier sessions are never posted so. Only your own file can hold `report`.
- **`[never]`**: the model is not offered `report`, the host drafts nothing and nothing is sent. `writfold kb report draft` still works.

A project's `.writfold/harness.toml` can put `report` in `[ask]` or `[never]`, never `[hold]`. `[reports]` is yours alone, and a project file that holds it refuses the session start:

```toml
# harness.toml in your operator folder
schema = "writfold-harness/1"
[hold]
scopes = ["report"]
[reports]
deny = "report-deny.toml"   # beside this file; words that are never posted
to = "owner/name"           # another tracker, for a fork
```

The deny list is a `writfold-deny/1` file with `audience = "report"` and `rules = ["name: pattern", …]`. A hit takes the first option out of the box, which names the line and the rule. A list that is missing or does not parse refuses the session start. The commands `kb reports show` prints name the default tracker: `to` is read by the harness.

## Modes and the two harness files

How much you are asked is a **mode**. The status line names it first, with
what it asks.

| Status line | What it means |
| --- | --- |
| `confirm · asks before every change` | every edit and every writing command is asked |
| `auto · asks beyond the work tree` | the default: what a standing holds proceeds |
| `flow · asks to leave the sandbox` | what `auto` asks, but a commit of the work tree proceeds and the network is asked once a session; `network on` after `flow ·` once you said yes |
| `OPEN · no sandbox · nothing is asked` | commands run as you, with no sandbox |
| `OPEN · sandboxed · nothing is asked` | open, where a harness file keeps commands in the sandbox |

`Shift+Tab` goes confirm, auto, flow and round; `/mode NAME` and
`writfold --mode NAME` name one. The main agent's model is told of a switch with its next request, in one note that says what is asked from then on (`the operator switched to open: commands now run as the operator, with no sandbox`; [#1583](https://github.com/writfold-dev/writfold/issues/1583)), and you see the note too. A switch is journaled, answers no waiting
request and stops no running call: the next call is judged in the new mode. A
resume keeps confirm, auto and flow.

| Call | confirm | auto | flow |
| --- | --- | --- | --- |
| Reading, `kb`, skills, mail, `ask` | held | held | held |
| A contained `run` that does not ask to write: the work tree is read-only for it | held | held | held |
| An edit, or a contained `run` with `write` | asks | held | held |
| `run` with `network` | asks | asks | [once a session](#the-network-in-flow) |
| `run` with a folder outside the work tree, or `read`, `search`, `edit` there | asks | asks | asks |
| A child on [a model on no list](#a-model-for-each-child) | asks | asks | asks |
| Delivery check, publishing | asks | asks | asks |
| [`commit`](#committing) | asks | once a branch | held |
| A push typed into `run` | asks | asks | asks every time |
| Posting a report draft ([`report`](#how-much-you-are-asked)) | asks | asks | asks |
| `run` with `outside` (no sandbox) | asks | asks, never held | asks, never held |

### What was not asked

A call that runs because the mode lets it, with no file's word and no yes of
yours, is counted. `/approvals` lists the counts under the approvals, a line a
mode, a number a right: `held by flow: change 3, commit 1`. Reading and a
command that asks for nothing are not counted. The journal's line for the call
names the mode (`held_by`) and the rights (`held`). The count is a record: no
question and no refusal comes from it. A call is counted when it is sent to
run; after a switch while it waits its turn, the count names the mode it was
sent in and the journal the mode it started in.

### The network in `flow`

The first contained command that asks for the network raises a box of its
own: **wants the network for this session**. It says what a yes gives every
contained command from then on: it may send and receive, any host; it can send
out the work tree, the work folders and the folders shown; it can reach
services on this machine and on its network; your home folder and your
sign-ins stay hidden. A yes lasts until the session ends, a resume keeps it
and says so, and the status line reads `flow · network on`. `/forget N` ends
it. It is read in `flow` alone: after a switch to `auto` or `confirm` the
network is asked again. No yes of yours stands over a file that says `ask` or
`off` of the network, over a rule, or over a right a child was not given. A
box that asks for something beside the network (a folder, a publish) is the
ordinary box, and its yes keeps no network.

A push has no such answer yet: it is asked every time, in `flow` too
([#858](https://github.com/writfold-dev/writfold/issues/858)).

### The `/mode` screen

`/mode` opens a screen: the four modes, and for the one the cursor is on what
each kind of call gets now and who says so. `↑↓` move and change only the
table; `enter` switches to the mode, as `/mode NAME` does; `esc` leaves.

- **now** is `✓ runs`, `! asks` with how long a yes can last, or `✗ never`.
- **set by** is `the mode`, `your file`, `the project's file`, `both files` or
  `a reserved place`, and `, you` where you have allowed some of it in this
  session.
- The rows are about the session's own agent. A rule of your policy can still
  ask or refuse one call, and a child has only what it was started with.

The words come from the decision that judges a call, so the screen keeps no
list of its own. On a short terminal the modes stand in one row and `pgup` and
`pgdn` scroll the table.

### Open

In **open** there is no sandbox and no question: every command runs as you,
with your files, the network and your sign-ins. **No way back:** changes to
files stay, what was sent stays sent, and rewind takes back the conversation
only. A command there can push by itself, so publishing is not asked either.
Still refused: what a rule denies, what a harness file turns `off`, a command
under `[never]` (`outside:...`), and `edit` or `create` in the reserved places. A child
that may not write or has no network stays contained.

**Where a file turns something off** that a command with no sandbox could do
anyway (`publish`, `network`, `folders` or `outside`, among others), every
command stays in the sandbox, and the status line, the box of open and `/mode`
say `sandboxed` instead. Nothing is asked there either.

Nothing else is asked about or missing a setting there. `read`, `search`,
`edit` and `create` reach any folder, but for
[what no file tool does](#files-beyond-the-work-tree); a site is fetched with
no list, a child runs on any model the provider has, tool roots nobody
accepted bring no box, and a gate that declares no `outputs` runs.

**A command in open runs as you**, so it can read your sign-ins and change your
`harness.toml`, the mode of a later session included. What the file tools
refuse is no wall against it. To bar that, write `outside = "off"` or a rule
that denies. With `outside = "off"` a command stays in the sandbox and may not
write `~/.config/writfold`, but in open a folder it names to read, a sign-in
place included, is still shown to it; `folders = "off"` or a rule that denies
bars that.

A rule that says `ask` does not ask in open: the call runs, and one quiet line
says which rule asked and that open let it through. **A project that must stop
something writes `deny`** (or the file says `off`).

A rule that denies for something owed does not pass in open. In the other modes
the third time the same call is refused becomes a question to you; open asks
nobody, so the call stays refused, each time, until what is owed is met.

A call that has not started when you leave open is judged again in the mode it
starts in. If it would be asked about there, it does not run and its result
says so.

Only you can turn it on, in one of three ways:

- `writfold --open` starts in it, and puts it into `Shift+Tab` for that run.
- `/mode open` shows a box that says what open means. It starts on No. **Yes,
  for this session** turns it on and makes it a fourth stop of `Shift+Tab`
  until the session ends.
- **Yes, and keep it in Shift+Tab from now on** also writes
  `[mode] open_in_cycle = true` into your own file.

No model, tool, child, project file or message can turn it on. A resume starts
in auto and says `was open; now auto`. It is refused where a ceiling is lower,
and with `--prompt` or `--script`. While it is on, the status line stands on
the warning colour and the prompt's frame names it; without colour the words
stand in square brackets.

### A claim before each act

A call is judged by what its tool says it will do. Just before a tool writes,
reads, connects, starts or delivers, it claims that act, and the target is
classified at that moment by the same classifier. A claim the call holds
passes. One it does not hold is put to the kernel under what was said when the
call started: if the mode and the rights pass it with no question, the act is
done; a question, a `no` or a right a child lacks refuses it, and nothing is
asked in the middle of an act. Either way the result, and so the journal,
carries the claim and what was held, and says why: the tool, asked again,
declares other than it did when the call was judged (what the call names has
moved, so call it again), or the tool never declared the act (a bug of
Writfold's), or the act was not passed when the call was judged.

A claim is not a lock. These are its limits:

| Where | What is left open |
| --- | --- |
| `run`, `kb gate run` | only the command is claimed; what it does is held by the sandbox, and in open by nothing |
| `read`, `search` and `edit` in a tree | the target is claimed by its path and then opened by path, so a link swapped in between is followed; an edit still re-checks the file's digest |
| a new file | its missing folders are made after the claim |
| `search` | the folder asked for is claimed, not each file under it |
| `web` | each origin is claimed before it is asked, a redirect's too; the fetcher's own file of the page is not claimed |
| project rules matched by path at `pre-tool` | they are not looked at again when a target has moved |
| `commit`, `worktree` | one claim covers the Git commands of the call, and Git works by path |
| `adopt`, `report`, `deliver`, `kb`, `skill` | one claim, then a library writes |
| `read`, `search` | Git is asked with no claim which commit a file is at, where its folders are and what it ignores |

Filing a fetched page in an attached store is a record of the KB's: `web`
claims it as one, and only for an agent with the write right.

Beyond the trees `edit` writes through the folder it holds open
([#1002](https://github.com/writfold-dev/writfold/issues/1002)), and its
claim is of where that folder is now.

### Files beyond the work tree

`read`, `search`, `edit` and `create` take the full path of a file outside
the work tree and its work folders. Outside open this is a question. A read is
allowed for the call or, by folder, for the session; a sign-in place such as
`~/.ssh` is asked every time. An edit is allowed for the call, or its folder
becomes a work folder. The path is resolved once, links followed, and the tool
opens exactly the file that was judged: a link changed in between stops the
call. Git is not run in such a folder, and `.git` and `.writfold` there stay
reserved for `edit` and `create`. `[folders] off`, a rule that denies, and a
child without the right refuse, as for `run`.

A file is judged where its folder lies, so a file directly in your home folder
is asked about every time, and so is anything under `/proc`, `/sys` and `/dev`.
A read takes the first 4 MiB of a file there and says when it cut.

Of a file of the work tree or of a work folder, `read` takes in the first 16 MiB, in whole lines ([#1628](https://github.com/writfold-dev/writfold/issues/1628)). The answer of a longer file says that there is more; it covers only part, and `edit` does not take it as sight of the file. Take later lines with `run` (`sed -n`, `tail`), or `search` the file, and change it with `run`: `edit` says so.

Some things no file tool does, in any mode:

- `edit` and `create` never write `~/.config/writfold`, or the one under
  `$XDG_CONFIG_HOME`, and a command may not name it, or something in it, as a
  folder to write. A command in the sandbox that
  is shown a folder holding it, such as `~/.config`, finds it empty and
  read-only there: nothing in it is shown, not your settings, not the stored
  sign-in, and not a file that appears while the command runs. Where the command
  may write that folder, the box says so. Naming a folder to
  write, or adding a work folder, is not refused for holding it, however deep;
  a folder to write that holds a link on the way to it is, since a link cannot
  be kept. Wherever it lies in a folder a command may write, as in a dotfiles
  repository that `~/.config` links into, the command finds it empty and
  read-only there too, and each folder between the two stays in place: it cannot
  be renamed or removed, and a file cannot be renamed into or out of it
  (`mv` copies instead; a plain rename fails with `Invalid cross-device link`).
  Folders of it that are not there yet are made before the command starts, so
  that the command cannot make them. A command that starts inside it is told
  under its result that it saw none of the files there.
  A link to it inside the work tree or a work folder is not kept, and where a
  command can run in the sandbox the session says so at its start, or at
  `/work`: do not keep such a link in a project you let a model change. A
  session does not start with its work tree in Writfold's folder, except in open
  where nothing keeps a command in the sandbox. Reading your `harness.toml` by a file tool is asked
  like any sign-in place.
- `auth.json` there, by any name, is opened by no file tool: a sign-in token
  has no place in a model's context.
- The entries of Writfold's own process under `/proc` are opened by no file
  tool: its environment can hold a key.

### The operator's folder

Every private file Writfold keeps for you (`harness.toml`, `auth.json`, `AGENTS.md`, `efforts`, `history`, `accepted-tool-roots`, `added-tool-roots`, `report-deny.toml`) lives in one **operator folder** ([#1677](https://github.com/writfold-dev/writfold/issues/1677)): `$XDG_CONFIG_HOME/writfold` when `XDG_CONFIG_HOME` is set and absolute, else `~/.config/writfold`. If `harness.toml` exists only under the other path, the session refuses to start and names both paths so settings are never skipped silently. Both `harness.toml` and `.writfold/kb.toml` are read by the same TOML reader (`writfold-sources`), and each settings file is read once at startup.

### Modes and statements in the files

Your own `harness.toml` in the operator folder:

```toml
[mode]
start = "flow"          # confirm | auto | flow; "open" starts in auto
open_in_cycle = true    # written by the box's "keep it"

[[mode.under]]          # a ceiling for sessions below a folder
path = "~/clients"
most = "auto"
```

A project's file may only set a ceiling, `[mode] most = "auto"`. A project
file with another key of these refuses the session start.

With no operator (a script or a pipe) a session is never looser than auto, a
question is a refusal, and its `next:` line says `none without an operator`.

A rule's deny is never a question, in any mode.

A session approval is of one of two kinds. The network is approved by a
command prefix of at least two words, for one plain argv. `outside` is
approved for one command only, the one its box showed: the same words, from
the same folder, with the same network and the same folders shown. A guarded
push or publish has no session approval.
**Folders to read and work folders** are approved by their paths, whatever the command is:

- The box for a call that asks for folders has a checkbox "These folders:
  show read-only" (or "Work in this folder"), with the exact paths, links
  followed. Sent with Yes, it keeps them until the session ends.
- Under "Wider than this call", the box also offers **Keep for sessions
  started in this folder** ([#1314](https://github.com/writfold-dev/writfold/issues/1314)),
  sent only with Yes together with the session answer. It writes a
  tree-scoped `[[hold]]` entry with `in = "<work tree>"` and `read:<path>`
  or `work:<path>` into your own `harness.toml`.
- At the start of a later session in that tree the kept folders are active,
  the opening rows say `N folder(s) kept from earlier sessions · /work lists them`,
  and `/work` marks them `kept`. `/work drop N` asks whether to forget the
  folder for later sessions too (`/work forget PATH` or `/work drop N --forget`).
  Start with `--no-kept` to ignore them for one session.
- Never kept: a folder that may hold a sign-in, the home folder, a holder of
  the tree, or a tool root. A kept folder that no longer leads where it did is
  dropped at startup and named. An absent sitting (`--prompt` or `--script`)
  does not load kept folders.
- A later call is not asked for its folders when every one is an approved
  folder or lies under one, and it only reads them. Its other needs are
  asked as before, and the box says which folders are shown already.
- A folder to write is asked every time unless made a work folder. So is a
  folder that may hold a sign-in: one that is, lies under or holds `~/.aws`,
  `~/.azure`, `~/.cargo/credentials`, `~/.cargo/credentials.toml`, `~/.claude`,
  `~/.claude.json`, `~/.codex`, `~/.config/age`, `~/.config/chromium`,
  `~/.config/containers`, `~/.config/gcloud`, `~/.config/gh`,
  `~/.config/git/credentials`, `~/.config/google-chrome`, `~/.config/hub`,
  `~/.config/op`, `~/.config/sops`, `~/.config/writfold`, `~/.docker`,
  `~/.gem/credentials`, `~/.git-credentials`, `~/.gnupg`, `~/.kube`,
  `~/.local/share/keyrings`, `~/.m2/settings.xml`, `~/.mozilla`, `~/.netrc`,
  `~/.npmrc`, `~/.password-store`, `~/.pgpass`, `~/.pypirc`, `~/.ssh` or
  `~/.terraform.d`. One under `~/.config` counts under `$XDG_CONFIG_HOME` too.
  `[run] signin = ["~/.config/tool"]` in your own harness file adds to the
  list; nothing removes from it. The offer of a tool root reads the same
  list, and bars more.
- A call runs only if its folders still lead where they did when it was
  judged, so a link swapped in later does not widen an approval.
- A resume keeps folder approvals and says so in one row. They are in the
  session's journal and in no other file. An approval by a command's words
  ends at a resume. A child is covered only if its own
  grants let it read.
- `/status` and `/approvals` list the approvals with a number; `/forget N`
  drops one.

A call that needs more than one thing, such as the network and a folder, is
one question that names each, with a row saying why it asks and, where there
is no answer for the session, a row saying why not. It runs unasked only when
each is held or approved, and one yes covers all of them. A push is covered
only by words that name it.

Two files can change a standing, both `schema = "writfold-harness/1"`, using
four statement tables ([#1354](https://github.com/writfold-dev/writfold/issues/1354)):

```toml
[hold]   # the operator's own file only
scopes = [
  "network",
  "network:gh issue list",
  "host:crates.io",
  "web:https://docs.rs",
  "model:gpt-small",
]

[[hold]] # scoped to one work tree (kept folders, per-project send)
in = "~/work/site"
scopes = ["read:~/reference", "work:~/work/lib", "send:kimi"]

[ask]
scopes = ["publish", "outside:docker run"]
wait_s = 300             # a request waits this long for the operator

[never]
scopes = ["deliver", "outside:git push", "network:curl"]

[only]   # of this kind, nothing but these
scopes = ["web:https://docs.rs", "host:crates.io"]

[instructions]
load = false             # your file only: give the model no AGENTS.md
```

- A scope is `kind` or `kind:target` across `change`, `commit`, `network`,
  `web`, `read`, `write`, `work`, `outside`, `push`, `publish`, `deliver`,
  `model`, `send`, `host`, and `report`. An unknown kind refuses the start
  and names the line.
- Any of the four tables may be repeated as `[[hold]]`, `[[ask]]`, `[[never]]`,
  or `[[only]]` with `in = "<tree>"` so its statements apply only in that
  work tree.
- `.writfold/harness.toml` in the repository (under the policy pin) may use
  `[ask]`, `[never]`, and `[only]`. It can never contain `[hold]`: a
  repository cannot widen what the operator allows.
- Command scopes (`outside:<cmd>`, `network:<cmd>`) match against every
  invocation the command reader finds (through `sh -c`, `eval`, `env` and the
  like); an unreadable command counts as covered for `[never]` and `[ask]`,
  and never for `[hold]`.
- Your own `harness.toml` in the operator folder is never read from a
  repository. Neither file can hold `outside`.
- Older keys (`[effects]`, `[web] allow`, `[outside] never`, `[model] children`,
  `[[kept]]`, `[run] pass`) are refused at start with one line naming the
  statement spelling.
- `/mode` lists each kind, the word in force, and the statement (with file
  and line) that sets it.
- `[ask] wait_s` is how many seconds a request waits for the operator
  (at least 1; left out, it waits for ever). When it passes the call is
  refused with `the operator did not answer in time`, and the agent is
  told to ask again or to raise `ask.wait_s`. A project file can only
  shorten the operator's wait, never lengthen it.

The effective standing is the stricter of the two (`approval::effective`,
proved: `project_never_widens`). A file that does not parse, names an
unknown scope or has `[hold]` in a project file refuses the session start and
names the file and line.

While a request waits, `Ctrl+O` opens it whole in the pager: the command in full at the pager's width, the agent's reason, the rung, every folder, what it adds, what the command would have had without it and the digest an answer names. Nothing there answers the request; `Ctrl+O` or Esc returns to the box with its focus kept.

## The decision box

When an agent needs you, a box opens over the prompt, and takes its place once it has the keyboard. Each waiting request is a tab: who asks, what kind it is, and a sign (`!` a permission, `?` a question, `✓` and `✗` a kept answer). A permission shows the whole command, a line break of the command's own as a new row and a row that only wraps with `┆`, then what it reaches, why, and **Yes**, **No** and **Other** (no, with words for the agent). It opens on No, so Enter alone never approves. What is wider than this one call is a checkbox of its own, sent only with Yes. A question shows its options, with checkboxes where several can be picked.

With one request, Enter sends the answer. When several wait as the box opens, each answer is kept in its tab and nothing is sent until **Submit** on the **Review** tab, which lists every command and decision. Requests may be answered in any order; each answer names its request. A request that arrives later adds a tab and changes neither the open one nor what Enter does.

**Who has the keyboard.** A box takes the keyboard by itself only while the prompt is empty, no list is open, and one second has passed both since the box was first shown and since your last key. Until then every key goes to the prompt and its lists, which stay under the box, and Enter does there what it does without a box. Once the prompt has held anything (a draft from before, a paste, or what you typed under the box) that box waits for `ctrl+g`, however long you pause and also after you sent the prompt. Its last row says `ctrl+g to answer` as long as it waits. `ctrl+g` again gives the keyboard back and leaves the draft untouched. The next request is a box of its own: it waits its own second, or for `ctrl+g`. A `ctrl+g` pressed in the same moment the box appears gives it nothing, and a line under the prompt says so: press it again. If the program stood still for more than half a second (stopped, or a busy machine), the box's second starts again with the next frame. So a `1` and Enter typed in that second go to the prompt and are sent as one, and answer nothing. A box you gave the keyboard with `ctrl+g` keeps it through such a pause. A box you asked for yourself, such as the one of `/goal`, takes the keyboard 300 ms after it is shown if you pressed no key since the command; the one of `/mode open` waits the full second, since its yes takes the sandbox away. The same rule holds for every box: requests, questions, the goal's, the first start's, the one of open and a report's.

While a box waits, a click on it does nothing, `Esc` and `Ctrl+C` are the prompt's, and `Ctrl+O` shows the whole request. On a short screen a waiting box shows its first rows and its last one; a command that was cut that way does not count as read.

Once the box has the keyboard, a letter that is none of its keys is dropped, never sent to the prompt behind it, and the box's last row counts the dropped letters ([#1504](https://github.com/writfold-dev/writfold/issues/1504)); an Enter after one waits for an arrow or a key of the box. An Enter in the second after you answered a box, with no other key between, is dropped, so that one pressed twice does not send your draft; a line says so. Over a draft, a letter or a digit only moves the focus and Enter answers; so does `y` for a call outside the sandbox or a publish. A command taller than the box must be read to its last row before it can be allowed: the box takes as many rows as the screen has, `PgDn`, `Space` and the wheel page the rest, and until then `y`, `1` and Enter on Yes show the next rows and answer nothing. Reading it in the pager (`Ctrl+O`) counts.

| Key | What it does |
|---|---|
| ← →, Tab, Shift+Tab | the request to the left or right, or Review |
| ↑ ↓, j k | the choices; on Review, scroll first |
| PgDn PgUp, Space, the wheel | page a command that is longer than its window |
| Enter | what the last row says |
| 1 to 9, Space | pick a choice, or tick a checkbox |
| y, n, o | Yes, No, Other (type the words, then Enter) |
| [ ] | on "This command": fewer or more words |
| Esc | No on a permission, dismiss on a question; on Review, go back |
| Ctrl+O | the whole request in the pager |
| Ctrl+G | the box takes the keyboard, or gives it back to the prompt |

## Naming files with @

Type `@` in the prompt and the files of the work tree are listed under it.
What you type after it keeps the files that hold those letters, whatever
the case, in four groups: the file's name holds them as one run, the path
does, the name holds them in order, the path does. In a group the shorter
path stands first. The matched letters are marked. A path too long for the
row loses its front at a `/` (`…/net/retry.rs`, `...` in ASCII), so the
file's name is whole. Up and
Down move, Enter or Tab puts the file in the prompt and never sends it, and
Esc closes the list, keeps the text and stops no turn. A name typed out in
full and followed by a space, or sent, counts as picked when it names
exactly one file of the work tree.

A file found late goes in above the row in focus, and the focus stays on that
row until you move it or type another letter. While the tree is still being
listed and no file holds your letters yet, Enter and Tab wait up to 200 ms for
one. Then they do nothing: the prompt stays, and a line says that the files
are still being listed. Press the key again, or Esc and then Enter to
send the word as text. When the file in focus is gone, no row has the focus
until you move to one.

When the prompt goes to the model the harness reads each picked file with
`read`, in the prompt's order, before the request. It is a call like any
other: your rules judge it, a `deny` rule keeps every byte of the file out
of the request and the journal, the transcript shows it and it has a
receipt. A queued prompt reads its files when it is released. One prompt
carries at most eight.

Nothing else reads a file. A pasted or recalled `@name`, a word the list was
closed on, a path that starts with `/` or `~` or holds `..`, and an `@` in
the middle of a word are text. Ignored files are not listed. A name sent
before the listing reached it goes as text, and the harness says so.

A folder is a row that ends in `/`. Tab goes into it and the list shows
what it holds; Enter picks the folder itself, and so does a space after its
`/`. A folder typed out is read as it is on disk, ignored or not. A picked
folder gives the model the names under it, by a `search` call that lists it,
and no file's text. A long listing is cut as `search` cuts it and says so.
A rule on `search` is judged by the folder's path.

One prompt's files bring at most 256 KiB of text together, each no more
than a `read` returns. The text file that passes the total gives its first
whole lines, says `partial` and ends with the `read` that goes on. A text
file after that is named and not read: `the 256 KiB of this prompt are used`.
A picked PNG goes through the same `read` door as a model's read when the
model takes images (at most four new pictures per prompt; see
[Pictures](#pictures)); a picture is counted by its token weight and does not
spend the 256 KiB text budget. A non-PNG image (JPEG, GIF, WebP), a PNG on a
model that takes no pictures, or any other file that is not text sends no
byte of itself, only what it is and its size in bytes, `KiB` or `MiB`
(`path only`, `coverage=unknown`, nothing recorded as seen); a model's own
`read` of a file that is not text answers the same `path only` line and
records a plain tool call keeping the path rather than `file.read`
([#1591](https://github.com/writfold-dev/writfold/issues/1591)). A picked
picture that does not go shows a row starting with `✗ not attached` and its
reason, and the prompt is sent in every case. A file that has gone by the
time the prompt is sent is said to be.

## Pictures

In `writfold agent`, a PNG read with `read PATH` or picked with `@PATH` is
sent inline to a model whose row declares image support. Nothing is drawn as
an image in the terminal: the transcript shows one row naming the kind,
dimensions, file size, the first twelve hex characters of its SHA-256
digest, and the read number (`picture · PNG 1280×800 · 212 KiB ·
sha256:3f9a2c41d07e · #4`). A look has `coverage=unknown`, records a plain
tool call keeping the path, and never meets a `saw:file.read:` or
`saw:file.read.whole:` requirement.

### Limits and units

All picture sizes are stated in `bytes`, `KiB`, or `MiB` (base 1,024; never
`KB` or `MB`). Limits are measured in bytes of the file on disk; on the
Responses wire a picture is base64-encoded inline (roughly a third more
bytes on the wire, at fixed detail `high`, never as an external URL or
uploaded file id).

- **Format:** only PNG (recognized by its 8-byte signature, never by file
  extension). A JPEG, GIF, or WebP answers `path only: an image, <size>:
  only PNG is sent`.
- **One picture:** at most 1 MiB, at most 4,096 pixels on each side, and at
  most 8,847,360 pixels in total, with valid `IHDR` dimensions in the first
  24 bytes.
- **One request:** at most 8 held pictures carried at once, and at most 4
  new pictures brought before the next request (so at most 4 picked pictures
  in one prompt). When more than 8 pictures are held, the oldest are taken
  out in a batch leaving the 4 newest.
- **One session:** at most 256 MiB stored under
  `<git-dir>/writfold/pictures/<session>/<sha256>`.
- **Repeated failures:** bytes that were in two failed requests to the same
  model in the session are refused at `read` (`two requests that carried ...
  failed; it is not sent to this model again in this session`).

### Provider limits and stated token weights

Every OpenAI Responses row (`gpt-6.3-astra`, `gpt-6.2-sol`, `gpt-6.1-terra`,
`gpt-6-luna`) enables images with a conservative ceiling of `image_tokens =
4,096` per held picture (counted as `4 × 4,096` characters for cuts and
added before compaction is judged due). OpenAI's documented Responses API
limits (up to 50 MB total payload / 20 MB per PNG image, inline
`input_image` data URI supported in both user messages and tool outputs) sit
strictly above Writfold's 1 MiB / 4,096-side / 8,847,360-pixel limits. At
fixed `detail: "high"` under OpenAI's documented Responses tile model
(512×512 tiles, 85 base + 170 per tile after fitting shortest side ≤ 768 and
longest ≤ 2,048), each reference size stays well under the 4,096-token
ceiling:

| PNG dimensions | Scaled tiles (Responses `detail: "high"`) | Documented token weight | Stated row ceiling (`image_tokens`) |
|---|---|---|---|
| 1×1 | 1×1 (1 tile) | 255 | 4,096 |
| 512×512 | 1×1 (1 tile) | 255 | 4,096 |
| 1920×1080 | 3×2 (6 tiles) | 1,105 | 4,096 |
| 4096×2160 | 3×2 (6 tiles) | 1,105 | 4,096 |

Rows not in the model table default to unstated (no images sent).

### What the model and operator are told

Every case says what happened and the next step. Words in the conversation
and in the transcript always say **taken out** (never `left`):

- **Model takes no pictures:** `path only: an image, <size>: this model takes no pictures` (nothing stored).
- **Non-PNG image:** `path only: an image, <size>: only PNG is sent` (nothing stored).
- **Range or `plain` on a picture:** `error: a picture has no lines; next: read <path>`.
- **Over 1 MiB / too wide / unread header / fifth new picture / session store full / failed twice:** refused at `read` with the exact limit and `next:` step; for `@`, shown as `✗ not attached: <reason>` while the prompt still sends.
- **Taken out after provider refusal (400, 413, 415, 422):** unaccepted pictures in that request are taken out for good, synced to the journal (`picture_left`), and the request is sent once more without them (`◆ <n> picture(s) taken out: the provider refused the request that carried it/them (<code>)` / `the request was sent once more without it/them`). The conversation holds `[picture taken out: the provider refused the request that carried it (<code>); next: a smaller or different copy, written with a command]` (never `next: read`).
- **Taken out after another final failure (5xx, cut stream):** unaccepted pictures are taken out and the turn ends (`◆ <n> picture(s) taken out: the request that carried it/them failed` / `<paths> · the agent can read it/them again`). Unjudged errors (no connection, 401, 403, 429, or operator stop) blame nothing.
- **Taken out for room (>8 held):** the oldest pictures are taken out down to the 4 newest (`◆ <n> picture(s) taken out for room: a request carries at most 8` / `the <n> oldest; the 4 newest stay · the agent can read them again`).
- **Taken out on resume or missing store copy:** a picture in a request without a recorded end is taken out (`the session stopped while a request carried it`), and one whose stored file is missing or altered is taken out (`the session's copy of it is gone`). Resume never re-reads the original path on disk.

### Bytes as they are and stripping metadata

Writfold sends the PNG file's bytes unchanged so the SHA-256 digest matches
the file on disk and no image decoder runs in the host process. A PNG can
carry ancillary text chunks (comments, timestamps, software tags). To strip
ancillary metadata before reading a picture, write a stripped copy with a
command first and read that copy:

```sh
magick docs/mock.png -strip target/mock-clean.png
```

or with `exiftool`:

```sh
exiftool -all= -o target/mock-clean.png docs/mock.png
```

A picked path is drawn in the colour of what the harness does itself, in the
prompt and in the sent prompt, and the end of the status box's last row says how many go with it
(`2 paths go with it`). With no colour the count is the sign. A pasted
`@README.md` is plain and not counted. A key typed inside a picked path makes
it text again and opens the list on that word.

Not built yet: line ranges, paths outside the work tree,
and a bare `@` showing changed files first.

## Naming skills with /

Type `/` where a word can begin, anywhere in the prompt and on any line, and
the declared skills are listed under it. What you type after it keeps those
whose ID holds the letters: that ID first, then those that begin so, then the
others, the shorter first. Up and Down move, Tab or Enter puts `/ID` in the
prompt and leaves the rest of the text. Enter sends the prompt when the word
already is the ID in focus. A letter typed or removed puts the focus back on
the first row. Esc closes the list until the next letter and changes nothing
about what acts. On a skill that cannot be loaded, Tab and Enter do nothing
but say why, and the prompt stays.

A prompt that holds `/ID` of a declared skill loads it before the request it
goes with, as Enter in `/skills` does: the same record and digest, and the
plan of a skill that names one. A skill named twice is loaded once, and one
the conversation holds unchanged is not loaded again. In a running turn it
goes with the next request. A skill that cannot be loaded is said on a row of
its own, and its word stays text. One that was deleted since the session
began breaks the policy the session is pinned to, so the prompt is refused
too, as every prompt is then.

What acts is drawn in the colour of what the harness does itself, in the
prompt and once sent: a named skill, the word of a command, a picked path.
A word that has no such colour does nothing. So `/reviewer` is plain when the
skill is `review`, and so are `a/b`, `/home/u/x.rs`, an address, and all that
was pasted, recalled or put back with `ctrl+y`.

A command acts only at the start of a prompt. In the middle, the list shows
the commands that begin with your letters dimmed, `at the start of a prompt`,
and Enter does not pick them. A skill may also be a prompt's first word: the
skills stand after the commands in that list. One that has a command's name
is the command there and the skill elsewhere.

## Commands in the composer

Typing `/` opens the list of commands under the prompt. What you type filters
it, Up and Down move, PgUp and PgDn move a page, Tab completes the command,
Enter runs it, and Esc closes the list and keeps the text. The first commands
only show something, so Enter on a list you did not read changes nothing. No
command is visible to a model.

A first word is a command only when it is `/` and lowercase letters or `-`:
`/home/u/x.rs fails to build` is sent as a prompt. A command that does not
exist is not sent; the harness says so and names `/help`.

- `/help` opens the pager with the version, the commands and every key.
- `/status` says where the session stands: how it is signed in, the model, the session and its run with the open step, the policy it is pinned to, what contains a command, the instruction files, and what is held, asked or off in this mode.
- `/usage` (or `/cost`) opens [the usage screen](#the-usage-screen). Without a terminal, `--prompt /usage` (with `--session ID` for an earlier session) prints the same rows and sends nothing.
- `/show-plan` opens [the plan screen](#the-plan-screen).
- Neither `/status` nor `/usage` spends a request, and the model sees neither.
- `/goal` holds the session to [a goal](#a-goal): `/goal WORDS`,
  `/goal until "CMD"`, `/goal done`, `/goal drop`.
- `/work` lists the [work folders](#work-folders), `/work DIR` adds one and
  `/work drop N` ends one.
- `/approvals` lists the approvals given this session: those in force and those
  given once, each with the digest of the call the box showed.
- `/approvals revoke N`, or `/forget N`, ends a session approval: it is asked
  again. An approval given once is spent and cannot be revoked.
- `/model` lists the models, with the effort slider of the one in focus under
  them: ↑ and ↓ choose the model, ← and → its effort, and Enter takes both.
  `/model ID` and `/model ID EFFORT` choose without the list, for any ID. See
  [the model](#the-model).
- `/effort` sets how hard the model in use thinks. It opens a slider under the
  prompt; `/effort WORD` sets one without it. `/thinking` is read as `/effort`.
- `/compact` cuts the context now, between turns, and `/compact WORDS` says what the summary should keep. A block shows what was dropped, kept and put back.
- `/diff` shows the work tree against `HEAD` in the pager, untracked files included. No external diff or `textconv` program is run; your filters run as they do for the status line.
- `/kb VERB …` asks the KB, for example `/kb find timeout`, `/kb runs --open` or `/kb gate status`. Only verbs that read are run. `/kb` alone lists them. The answer is yours: neither command adds anything to the model's context or to the ledger, so `/kb find` does not satisfy a rule that wants the agent to search.
- `/skills` lists the skills the KB and the repository declare. Enter loads one for the main agent: it is recorded with its digest, like a load by the model, and goes out with your next prompt. Ctrl+O reads one and loads nothing.
- `/agents` lists the agent profiles, with their tools, budget and tree. The model spawns them, so ask for one in a prompt; Ctrl+O reads its file.
- `/resume` lists the earlier sessions of this work tree, and Enter goes on
  with one. `/resume ID` does it without the list.
- `/new` (or `/clear`) ends this session and starts another on the same KB and
  run. Nothing is deleted: the old session is in `/resume`. See
  [earlier sessions](#earlier-sessions).
- `/login` and `/logout` are under [starting it](#starting-it).
- `/quit` (or `/exit`) leaves, as `Ctrl+D` does.

## The usage screen

`/usage` takes the whole screen and `Esc` gives the session back as it was: the transcript where it was scrolled, and in inline mode your shell's scrollback untouched. The turn goes on behind it, and its numbers change as responses arrive.

It has three tabs. `←` `→`, Tab, Shift+Tab and `1` `2` `3` choose one.

- **Overview**, where it opens: what is left (below) and today's use across the top; then a calendar of your use by day, four figures under it, this session in a few rows and the record by model. When more than one provider is signed in, "What is left" holds one block per signed-in provider (the session's provider first), each naming who stated the numbers and when, while a provider that states nothing shows one line with its page; "By model" names models in full (`provider/id`) and groups them by provider. From 96 columns those stand in two columns; narrower, in one that scrolls; at 60 columns every provider keeps its heading and tightest window.
- **Session**: the main agent's context (the share of the window in use and where a cut is due), a table with each agent's model and effort, answered requests and tokens as the provider reported them, with their sums (a row says how many of its requests failed, when any did), and how you are signed in. A count the provider did not report is blank and the row says `not reported`.
- **Models**: the whole record by model: each model's share of the tokens, its requests, the days it was used and its tokens in, cached and out (named in full as `provider/id` and grouped by provider with exact per-provider subtotals when more than one provider has usage); then what was not counted and where the record is.

Beside the tokens read from the provider's cache, the Session tab says their share of the tokens in, for each agent and for their sum, where the provider reported the count. Where it also reports tokens written to the cache, a row under the table says them. The session's journal holds both, and for each response the seconds since that agent's previous request.

**What goes back to the provider.** Each response's own output items, its reasoning among them, are sent back as they came with the next request, so the model goes on from its reasoning and the request starts with the one before it, byte for byte. The reasoning is encrypted by the provider: Writfold keeps it in the session's journal, never shows it, leaves it out of a `--record` recording, and sends it only to the provider, account and model that made it. After `/model` or a different sign-in those items are dropped and a row says `cache break`; a cut and a rewind also start anew. If the provider refuses an item, the row says so and the request is sent once more without them. A child starts with none of its parent's.

`↑` `↓` or `j` `k`, PgUp, PgDn, `g`, `G` and the wheel scroll when the screen is short. `Esc`, `q` or `Ctrl+C` go back. Nothing you type there reaches the prompt. When an agent needs your answer the screen closes and shows the box. `--prompt /usage` prints the Session tab's rows. It is a reading, not a turn: `--session ID` may name any session, a person's or one that is running, and nothing of it is written ([earlier sessions](#earlier-sessions)). No price is shown. On a ChatGPT plan the Session tab names the page where OpenAI shows and limits your use, and repeats what the provider said if it refused a request for the limit.

**What is left.** A row a window: the share **left**, a meter that empties as you use it, and when it starts again (`resets today 17:32`, `resets Fri 25 Dec 14:02`), then the resets you have saved and your credits, as far as each was stated. A saved reset that expires within a week says its time too (`expires Sat 26 Dec 06:10`), one further off the day alone. `weekly` is a window of seven days, and a window with a length of another kind is named by it (`5 hours`, `monthly`). The row above them says who stated the numbers and when. Nothing is guessed: `100% left` is said only when nothing was used, `0% left` only when all was, a window whose reset time has passed says so and draws no meter, and with no statement there is no number at all.

- **On an API key** OpenAI states `requests` and `tokens` in its response headers (`as OpenAI stated them with request 18 of main`), with what is left of what. Before the first request of a session the newest statement in the record is shown, marked as from an earlier session.
- **On a ChatGPT plan** its responses state no limit, so the numbers are Codex's (`as Codex said`, [below](#what-is-left-on-a-plan)). Without them the section says why and what to do: Codex is not installed (install it, then run `codex login`), is not signed in (`codex login`, then `r` here), did not answer, or is only found inside the project, where it is not run; the page where OpenAI shows your limits is named each time. A question that fails keeps the numbers of the last one that answered, with their time and the failure under them; the status line keeps its share until that window's reset time has passed. If Codex is signed in to another account than Writfold, the section says so, with both addresses shortened (`b…@example.com`), and the status line shows no share from Codex, since it is not this session's; addresses are compared without regard to case and written nowhere.
- A request refused for a limit is quoted there. Under 80 columns the word `resets` goes, and limits for single models are left out.

`r` on the screen asks Codex again. Under the section, `Today` counts today's answered requests and tokens from the record of use. **What is counted** ([#1693](https://github.com/writfold-dev/writfold/issues/1693)): a request is *answered* when its counts arrived, a cut's summary like any other. The session's table, the record of use and [`sessions count`](#counting-sessions) count answered requests, so for one session they agree; a request that was refused or failed is in the session's table as `failed` and in neither of the others, and one you stopped is in none. A child's budget is spent by requests sent, so its row says those too, under the counts: `5 of 20 sent · 2 failed`.

**The calendar** counts the input and output tokens the provider reported for each day, for every agent of every session on this machine since the record began (below). A column is a week, Monday first, the newest at the right, 52 at most. A day's level is the quarter of the busiest day in view that it reached, and the legend says each quarter's bound in tokens. With colours it is a small or large square in four tones; in sixteen colours or with `NO_COLOR`, a bar of four heights; without UTF-8, a digit. `·` is a day with no use, and a blank is a day before the record began or one to come.

### The record of use

Each response of any agent adds one line to a file of yours, outside every repository: `$XDG_STATE_HOME/writfold/usage/YYYY-MM.jsonl`, else `~/.local/state/writfold/usage/`. The folder is readable by you alone. A line holds the time, the date where you are, the provider, how you were signed in (`plan` or `key`), the model, and the tokens the provider reported: in, of them cached, and out; with an API key, also the limits the response stated in its headers. A count it did not report is left out, not written as zero. No line holds a path, a repository, a session, a prompt, an account or a key.

- **Several sessions** write the same file. Each line is one append, so lines do not mix. Where one session looked while another was writing, there may be an empty line, which is passed over.
- **A crash in the middle of a write** can leave half a line. It is skipped and counted, and the next response starts on a line of its own.
- **A write that fails** (a folder you cannot write, a full disk) stops nothing. `/usage` then says `days  not recorded:` and why.
- **Old months** are rewritten once to one line for each day and model, with the same sums.
- **To turn it off**, put this in `~/.config/writfold/harness.toml` or in a project's `.writfold/harness.toml`. A project's file cannot turn it on: `record = true` there refuses the start.

```toml
schema = "writfold-harness/1"

[usage]
record = false
```

Deleting the folder loses the record and nothing else. A replayed recording of a provider adds no line.

### What is left on a plan

ChatGPT's sign-in states no limit to Writfold. OpenAI's own Codex CLI knows it, so on a plan the status line, `/usage` and `/model` ask the `codex` on your `PATH`, if you have one that is signed in (`codex login`): when `/usage` opens, on `r` there, when `/model` is typed, and for the status line while no turn runs, at most once in five minutes.

- One `codex app-server` is started for one question, in an empty folder under Writfold's state directory, and stopped with everything it started when it has answered, after five seconds, or when the session ends.
- It is told nothing of your project or session: no prompt, path or session ID, no `WRITFOLD_*` variable and no `OPENAI_API_KEY`. It starts no thread, so no model is called and nothing is spent.
- A `codex` inside the work tree or the knowledge base is never run.
- With an API key it is not asked. To turn the asking off, say `ask = false` under `[usage]` in your own harness file or a project's; a project's file cannot turn it on.

## The plan screen

`/show-plan` draws the run's [plan](run-graph.md) on the whole screen: the steps from the first to the last, each with its gates, and under the current step what it owes and the command that settles it. It says what `writfold kb plan status --gates` says. It changes no plan, runs no gate and spends no request.

Type it on an empty prompt: there is no key for it, so what you were writing has to be sent or cleared first.

`↑` `↓` move from row to row. `Enter` opens a step or a fold, and on an open step or a gate shows its record or receipt in the pager. `c` goes back to the current step, `r` reads again, `Esc` or `q` go back. Nothing you type there reaches the prompt. When an agent needs your answer the screen closes and shows the box.

On a run with no plan it lists the plans defined here; a plan file that does not read is named as such, and `writfold kb lint` says why.

The screen reads again when a `kb` or `run` call ends, when a turn ends, when the run's `plan/` folder gets a file, and on `r`. It reads the KB's index as it is stored and never refreshes it: the last row says when the gates were judged, `index N files behind` when the KB has moved since, and `index busy` while another process holds it, after which it tries again on its own.

While the run has a plan, a row over the status line says where it is, such as `plan  change   step 4 of 7 · review   owes 1 gate`. With a [goal](#a-goal) open the step stands in the goal's row where the terminal is 80 columns or wider.

## Counting sessions

`writfold sessions count` says what the sessions of this work tree cost and waste, counted from their journals ([#1419](https://github.com/writfold-dev/writfold/issues/1419)). `--session ID` counts one, or name journal files; `--json` gives the same numbers under stable names; `--kb DIR` as for a session. It calls no model, takes no lock and writes nothing, so a session that runs can be counted. It prints numbers, tool names and classes, never a prompt, a path, a command or an answer (a tool that is not one of the built-in ones is `other`), so you can paste it into an issue.

What you can act on comes first:

- **Wasted requests.** Requests in which every call failed, out of those that had calls (a request may hold several). Calls an agent repeated with the same arguments after they failed. Reads repeated with nothing in between: no edit, write, command, commit or worktree by any agent, no prompt of yours and no cut, since a command can change a file unseen.
- **Calls by tool.** Failures by class. A command that ran and ended non-zero, such as a failing test, is counted apart: it is what the command said, not a failure of the call. So are calls you stopped.
- **Questions**, by right: how often asked and how each was answered, beside the calls a mode held that right for without asking. The two together show what a mode saves.

`written by` names the versions that wrote the journals counted, with the number of sessions each where there are several. Then answered requests and tokens for each agent, the summaries of cuts among them and said apart (`of them, 1 is a cut's summary`; `summaries` with `--json`), result sizes by tool, and how turns ended. A turn is what one prompt started: a message you type while it runs opens no other. A turn that had no model request left is `out of requests`; in a journal from before v0.6.0-dev.91.7, which has no line for it, one that was answered with its last request is `answered, at the allowance`. A command ended non-zero by its exit, whatever it printed. What the journal does not hold is `not recorded`, never zero and never guessed: that the sandbox said no, the time (only the seconds between the main agent's requests are kept, your own waiting included), and what a mode held, in a journal where no line names it. A call that no line says the end of is counted as such, not left out.

A journal that cannot be read is named first, by its file, with why and the versions it names, the totals say how many journals they are from, and the command exits 1.

## A refusal

A refused call shows Core's reason, which names the rule, its file and what is owed, then one `next:` step:

```
✗ refused at pre-tool: writfold guard rule guidelines-first (enforced at the harness site): read the
  Rust guidelines before the code; …; owes: the harness has not reported a read of docs/rust.md …
  (rule: .writfold/guards/guidelines-first.toml)
  next: read docs/rust.md through the harness's read tool
```

The same refusal of something owed is shown twice, then put to the operator as a question; a rule's own deny (`require = ["never"]`, a delivery denial) is never put to the operator. A change to any file under `.writfold/` during the session refuses every call and names the file.

## The terminal

`writfold --demo` plays a scripted session with a made-up folder, branch, plan and three children on made-up models (the session's name is `demo`; nothing is read from the machine or sent). It plays inline: finished blocks go to the terminal's own scrollback, and only the live region below them is repainted.

| Key | What it does |
|---|---|
| Enter | send the prompt |
| Alt+Enter, Ctrl+J, or `\` then Enter | a new line in the prompt; the `\` goes |
| Esc | interrupt what is running; messages that wait go back to the prompt |
| ↑ on an empty prompt | take back the messages that wait |
| Ctrl+C | clear the prompt; on an empty prompt, leave |
| Ctrl+D | delete the character under the cursor; on an empty prompt, leave |
| Ctrl+O | the whole transcript, every agent's rows included, in a pager (↑↓ or j k, PgUp PgDn or b space, g G, `/` to search and `n` / `N` for next/previous match; Esc, q or Ctrl+O closes). When the cursor is on a folded paste in the prompt, Ctrl+O opens that paste alone |
| `/find TEXT` | open the pager at the first match of `TEXT` in the transcript (smart-case: case-insensitive while lowercase, case-sensitive once any uppercase letter is typed) |

The prompt is edited with the keys of a shell's line editor. A line is one you wrote, however many rows the screen needs for it. A long line wraps at a word, and inside a word only when the word is longer than the row.

| Key in the prompt | What it does |
|---|---|
| Ctrl+A, Home; Ctrl+E, End | to the start of the line; to its end |
| Ctrl+B, ←; Ctrl+F, → | one character back; forward |
| Alt+B, Ctrl+←; Alt+F, Ctrl+→ | one word back; forward. A word is letters, digits and `_` |
| Ctrl+W | delete back to the last blank |
| Alt+Backspace; Alt+D | delete the word before; after |
| Ctrl+U; Ctrl+K | delete to the start of the line; to its end |
| Ctrl+Y | put back what the last of those deleted, also after the prompt was sent or cleared |

A path picked with `@` stays picked only whole: delete part of it and it is text. Deleted whole and put back, it is picked again. Some terminals send nothing of their own for Ctrl+← and Ctrl+→; use Alt+B and Alt+F there.

A session takes the whole screen (#873). The prompt stays on the last rows and the transcript scrolls above it. When you leave, your shell's screen comes back with one line that says how to go on with the session.

| Key or mouse | What it does |
|---|---|
| wheel, PgUp, PgDn | move the transcript; new output does not move it back |
| Ctrl+Home, Ctrl+End | the start, the end |
| drag; two presses; three presses | select text; a word or a path; a line |
| letting go | copies what is selected; the status box says how it went |
| Esc while the button is held | drops the selection and copies nothing |
| Ctrl+C with a selection | copies it and leaves the prompt as it is |
| Shift+drag | the terminal's own selection |

The copy goes to the clipboard of the machine you sit at. The first of these that is there takes it: `pbcopy` on macOS; on WSL `clip.exe` (looked for under the Windows system folder too, when it is not on `PATH`), then `powershell.exe`; `wl-copy`; `xclip`; `xsel`. Where no such program is, and over SSH, the terminal is asked, through tmux's buffer or directly (OSC 52). The selection stays reversed until the next key or press, and the status box says how it went:

| The status box says | What happened |
| --- | --- |
| `✓ copied 4 lines` | that program took the text and ended well |
| `✓ sent 4 lines` | only the terminal was asked; it cannot answer, so this is not `copied`. If it is not there, Shift+drag selects in the terminal itself |
| `✗ not copied: xclip: Error: Can't open display` | a program failed, did not end within 5 seconds, or there is none and the text is too long for the terminal. It stays until a key |

A copy holds the text and not what is drawn around it: no gutter of a code block, a result or a quote, no child's name in the pager, and a line the screen wrapped is one line again. Selecting a sent message that holds a folded paste copies the original pasted bytes whole (double-clicking the paste word copies that paste alone). The text is passed to the program on standard input and is not logged. Selecting works the same in the pager, in an opened agent and on `/usage`; dragging past the first or last row scrolls. Resizing the terminal width keeps both the scrolled position and any active selection anchored to the same block and offset rather than jumping to the end.

While a turn runs, a line over the prompt says how long it has taken and the tokens the provider has reported for it. When the turn ends, one line in the transcript says how it ended, the time, how long it waited for you, the calls and the tokens. A command's output shows as it is printed.

You can type while it works. The message stands over the prompt and goes with the turn's next request, after the results the model is waiting for, so it can change what happens next. If the turn ends first, the message starts the next one. If you press Esc, it goes back to the prompt and nothing runs until you press Enter. At most 32 wait.

```toml
# ~/.config/writfold/harness.toml
[screen]
mode = "inline"  # stay in the shell's scrollback; "full" is the default
mouse = false    # leave the wheel and selecting to the terminal
tips = false     # no tip under the working line
motion = false   # its glyph stands still
markdown = false # the model's answers are shown as it wrote them
bell = "asking"  # ring only for a question; false never rings
moves = false    # write every changed row again (see below)
account = false  # show `signed in` only in /status without the account address
```

`/status` also shows the session's full working folder path (since the status line shortens it), and both `/status` and `/resume ID` read disk on a background worker thread so key handling never blocks.

`WRITFOLD_SCREEN=inline` and `WRITFOLD_MOUSE=0` do the same for one session, and `WRITFOLD_BELL=0` rings nothing.

When the transcript moves up, the terminal is told to move its rows, and of a row that only grew the new end is written ([#1807](https://github.com/writfold-dev/writfold/issues/1807)). That is a fraction of the bytes, which counts over SSH. If your terminal shows rows in the wrong place, `moves = false`, or `WRITFOLD_MOVES=0` for one session, writes each changed row whole.

### The title and the bell

The terminal's title is `<folder> · working` while a turn runs, `<folder> · asking` while a box or a question waits for you, and `<folder> · idle` otherwise. On leaving, the terminal takes back the title it had, where it keeps a stack of titles, as xterm and tmux do; elsewhere the title is left empty. [#1589](https://github.com/writfold-dev/writfold/issues/1589)

The bell rings once, and only after a minute without a key: when the session comes to ask you something, when a turn ends without the model's answer (stopped, out of requests, a failure), and when a turn of five minutes or more ends. A run without the terminal interface writes no title and rings nothing.

When the context is at its limit while a turn runs, the status line says `cut at the turn's end`.

### A light terminal

The colours are made for a dark background. On a white one, say so in your own harness file, or with `WRITFOLD_THEME=light` for one session ([#1433](https://github.com/writfold-dev/writfold/issues/1433)):

```toml
schema = "writfold-harness/1"

[screen]
theme = "light"
```

Every tone that is words then has a contrast of at least 4.5:1 on white. Your own messages, the focused row and the rows of a diff keep their dark fills and the colours on them. `dark` is the default, and Writfold does not ask the terminal what its background is.

A paste is one edit and never sends the prompt; a leading UTF-8 BOM (`U+FEFF`) from a clipboard is stripped on paste and on submit so pasted `/commands` are recognized cleanly. An `Enter` already buffered behind a bracketed paste inserts a newline instead of submitting (terminals without bracketed paste send raw keys directly and cannot be distinguished from typing). It is kept as it came, tabs and control characters included, with every line end made one line feed, and the model gets it byte for byte: only its drawing is made safe. A tab is shown as four spaces in Markdown, diffs, and command output, and as one space in the prompt; a character that a terminal would act on or draws as nothing stands as text in the warning colour, such as `\x1b` or `\u{202e}`; the status line says how many of each kind a paste brought. Two rules decide what is named. **A command, why it is asked, a name, a path and a prompt** are shown whole: ESC and the other controls, the direction controls, and every code point that Unicode says may be left undrawn, zero-width characters and tags among them. Variation selectors are left, since they pick the form of the sign before them (U+FE0F makes an emoji of it). In a prompt, and only there, one joiner between two signs that are not ASCII, punctuation, a space or another joiner is left too, so that an emoji of several parts and a script that joins its letters read as written; a command names every joiner. **An agent's reply, a web page, a program's or a file's output** name the controls and direction marks only: a soft hyphen, a BOM, variation selectors, joiners and the other harmlessly invisible characters are left as the terminal has them. A paste that holds a NUL is not text and does not go in. In the mail line each line end is a space. The prompt holds 256 KiB; a paste that does not fit is refused as a whole, with a line that says so and stays until a key. A prompt of more than 8 KiB is recalled with Up until the session ends and is not written to the history file. The demo's model is scripted, so a prompt typed into it is shown as not sent.

A paste of more than 6 lines or 480 characters stands in the prompt as one word, such as `paste 1 · 180 lines`, on a fill, or in brackets where the terminal has no fill. It is still in the message byte for byte; only its drawing is folded. `!` in front of it says that it holds characters that are drawn as text or matched a likely secret pattern (such as an API key prefix, a `-----BEGIN` private key header, or a secret-like `KEY=value` line): a quiet, non-blocking warning in the status line names the paste number and line (`paste 1 may hold a secret (line 3) · it is sent as it is`) without repeating the secret bytes. Moving the cursor onto a folded paste opens a preview card under the prompt (first and last lines, size, and an `@name` note when present; one row on terminals shorter than 14 rows). Pressing `Tab` unfolds the paste in place (9 rows, or 3 on short terminals) for editing, marking the word `edited` once changed, and folds it back; `Ctrl+O` on a paste opens that paste alone in the pager.

When sent, each pasted block is delivered to the model between mark lines (`<paste N: M lines>` and `</paste N>`, widening the brackets if those marks already appear in the prompt). Those marks only help the model tell pasted text from surrounding prose and make no security or trust promise. The session journal records each paste's byte range so `/rewind`, taking a queued message back, and resuming a session restore the folded blocks and build a byte-identical model request. In the transcript, a sent prompt keeps each paste as its compact word with one dim summary row (`… 180 pasted lines · Ctrl+O`); opening the transcript in the pager shows the whole paste behind `│` with line numbers.

| Key | Next to the word | On it | In an unfolded paste |
|---|---|---|---|
| ← → | goes onto it | goes off it, before or after | moves by character |
| word and line movement, ↑ ↓ | a move that would end inside it ends on it | as from its edge | as in any text |
| `tab` | | unfolds it in place | folds it |
| `ctrl+o` | opens the transcript pager | opens that paste alone in the pager | opens the transcript pager |
| `esc` | | leaves the cursor after it | folds it; the next `esc` stops the turn |
| Backspace after it, Delete before it | goes onto it | removes it | removes a character |
| the keys that delete a word or more | take it whole when they reach it | take it | as in any text |
| `ctrl+y` | puts back what was removed, folded | | |
| a character, or another paste | goes where the cursor is | goes after it | goes into it |
| Enter | sends the prompt | sends it | sends it |

A prompt that begins with a long paste is never read as a command, folded or unfolded, also when blank space was typed before it. It stays a prompt when you recall it with `↑`, take it back from the queue or rewind to it, also in a later session ([#1511](https://github.com/writfold-dev/writfold/issues/1511)). With the cursor at the very end of an unfolded paste, after it, `esc` is the turn's. A prompt recalled with Up is plain text.

The terminal is given back on every exit path, including a panic on any thread: a panic hook restores the alternate screen, mouse and paste reporting, the cursor and raw mode before the panic message prints ([#453](https://github.com/writfold-dev/writfold/issues/453)). The check is not in the shipped binary: `apps/writfold-agent/examples/panic_restore.rs` builds the real `terminal.rs` into a probe (examples are not part of a release), a worker thread of which panics on an out-of-range index while `tests/panic_restore.py` holds it in a pseudo-terminal; the check reads the bytes written and the tty's mode while the process is still alive, so only the hook can have restored it. `cargo test -p writfold-agent` runs it (`tests/panic_restore.rs`); removing the hook from `terminal.rs` fails it.

A session whose terminal closes leaves, as with Ctrl+C twice, also under `nohup`: the last journal lines are written, the command that runs is stopped and the process ends ([#1178](https://github.com/writfold-dev/writfold/issues/1178)). `SIGHUP` alone does the same and gives the terminal back.

`writfold --load-test SECONDS` runs the standard load headless and prints frame costs; `python3 apps/writfold-agent/tests/inline.py target/release/writfold-agent` runs it live in tmux and measures launch to first prompt and key to painted cell from outside.

What a frame may cost is a table, `apps/writfold-agent/tests/screen_budget.json` ([#1806](https://github.com/writfold-dev/writfold/issues/1806)). Its first part is counted by a unit test: the bytes and the allocations of an unchanged frame, a key and a token in a session of 100, 1,000 and 5,000 blocks, of a change of width, and the bytes of a streamed answer. Its second part is counted by `python3 apps/writfold-agent/tests/screen_budget_pty.py path/to/writfold-agent path/to/writfold`, on a pseudo-terminal: how often the program wakes while nothing happens, how often while a question stands, the bytes a word costs and how long it takes to arrive. With a request out and no deadline or input, the provider holds its answer for two seconds. The session thread must not wake in that interval ([#1829](https://github.com/writfold-dev/writfold/issues/1829)); the transport and the thread drawing the turn are counted separately from it. A count over its budget fails. A time fails at twice its budget and a rate at half, for a busy machine changes them. The interface has no clock of its own while nothing happens: it sleeps until something comes or until the nearest time at which a frame would differ, and looks every 2 seconds in case one was forgotten ([#1793](https://github.com/writfold-dev/writfold/issues/1793)). If that look ever finds a change, `/status` has a row `screen` with the number of frames that waited for it; please report one. `wakes_pty.py` uses each screen a thread fills and fails on such a frame, as every terminal script does. `moved_rows_tmux.py` beside it plays random sessions in tmux and compares the screens with rows moved and with rows written.

### The model's markdown

An answer is laid out as it arrives. A construct is drawn once its end has arrived; until then it is shown as written.

| You read | The model wrote |
|---|---|
| bold; a first-level heading with a rule under it, a third bold and dim | `**text**`; `#`, `##`, `###` |
| slanted | `*text*` or `_text_`, around text that starts and ends with a letter or digit |
| code in its own colour, without backticks | `` `text` `` |
| text behind a bar, dim | `> text` |
| the text, then the address dim | `[text](address)` |
| a row across | `---`, `***` or `___` alone on a line |
| the code behind a gutter, with its spaces | a fenced block |
| a grid; a cell wraps in its column; `---:` and `:---:` align | a table |

A table whose columns cannot each keep 8 cells (or their own width, if less) is shown as written. `~~text~~`, task boxes, images and HTML stay as written too, and so does a glob or a name such as `*.py` or `snake_case`. A selection copies the text as it is drawn, without gutters and wraps. With `NO_COLOR` or a dumb terminal nothing can be bold, slanted or coloured, so `#`, `**`, `*`, `_` and the backticks stay; the grid, the bar and the rows across are ASCII.

Code in a fenced block that names its language, and in the rows of a diff, is coloured. On a light terminal, choose [the light theme](#a-light-terminal). Without it, fenced blocks stay in the terminal's own colour where `COLORFGBG` says the background is light. `NO_COLOR` turns colours off in either theme.

### The model

`/model` sets the model and its effort from the next request on. You may type it while a turn runs: the turn's next request already uses it. A child that is running keeps the model it started with, and a child started afterwards takes yours. The choice is journaled, so a resumed session keeps it, and the status box always names the effort beside the model.

One that is sent stands as its word (`high`). With none sent the model uses its own, and the box says so quietly: `(medium)`, in parentheses, where the provider has said which level that is, else `default`. Writfold learns it from what a response reports and from your plan's list of models once `/model` has read it; it is not guessed and not stored, so a new session says `default` until then. `/effort` puts the same parentheses on that level, and `/status` says who said it. On a narrow line the model's own effort gives way before the model's name is cut.

In the `/model` list, signed-in providers appear as grouped sections (the session's provider first), each heading showing the provider and sign-in on the left and its tightest remaining window (or `left: not stated`) on the right. Each model row shows its id, context window, efforts (`←`/`→` moves `[chosen]` on the focused row; unfocused rows show the range or `·`; `Enter` commits model and effort together with no second list), capabilities (`images · tools · cache`), operator note, and `children` when allowed for subagents. Unsigned providers appear as one row at the end; pressing `Enter` on one opens `/login <provider>` directly. Typing filters over `provider/id`, and `Ctrl+S` allows or disallows the focused model for subagents.

Switching to another provider mid-session carries over the session's messages, tool calls and results, and never sends one provider's reasoning items to another; switching back restores the first provider's own reasoning items so its request start stays unchanged. Picture acceptance resets for the new model. If the conversation already exceeds the target model's context window, the switch is refused (`not switched ... /compact first`) without sending a request. If the target provider is not yet allowed for this project (`[hold]` `send:PROVIDER`), a consent box starting on **No** asks before sending anything (allowing for this session or for this project). Without an operator (`--prompt`), `--model-id` on a provider outside the allowed set is refused naming the allowed providers; a project's `.writfold/harness.toml` cannot add `[hold]` `send:PROVIDER`. `/status` lists every provider's sign-in state and which providers are allowed for this project.

`/effort` sets the effort of the model in use alone. The slider has `default` and then the model's words: ← and → move the cursor, PgUp and PgDn go to the two ends, Enter sets the level and Esc closes. Letters stay text and move the cursor to the first level they begin, and Backspace corrects them. `●` is the level in use and `▼` the cursor. Where the terminal is under 60 columns, or fewer than eight rows would stay above the prompt, one row of words stands in its place with the cursor in brackets. It may be opened while a turn runs and interrupts nothing.

`default` sends no effort, so the model's own applies (in parentheses on the slider where it is known); `none` is the provider's word for no reasoning. A word is never carried from one model to another: another model starts on its own remembered or declared effort, else on `default`, and `/model ID` without a word takes that too. `/model ID` for the model in use keeps its effort. `/model ID` without a word changes the model for this session only and remembers nothing: a new session starts on `--model-id`, else your `[model] id`, else the default. `/new` and `/resume` keep the session's choice. A model that takes no effort says so, and for one whose efforts are not known `/effort WORD` sends any word a provider names.

The effort you set is remembered for each model, so a new session starts on it. Writfold keeps it in `~/.config/writfold/efforts`, one line for each model (`openai/gpt-6.3-astra high`); setting `default` takes the line out, and deleting the file forgets everything. The row of a choice says what was kept: `remembered for new sessions`, `not remembered:` and why, or `this session only: harness.toml sets medium`. An effort you name is remembered also when it is the one in use. A word sent with `--force` is not remembered. `/status` says where an effort is from: `(remembered)`, `(harness.toml)` or `(this session)`.

A name your plan does not list is answered at once and not set, and so is an effort the model does not take. Add `--force` to set it anyway. The name is checked only once your plan's list has been read, which happens when `/model` first opens it. With an API key any name is taken. If the provider refuses a request, the turn ends `failed` with the provider's own words, and the choice stands until you make another.

With a ChatGPT sign-in the list is what your plan offers, asked of the provider when the list first opens. If that fails, the header says why, and opening the list again asks again. With an API key the list is the models the harness knows, and nothing is asked. A model the harness does not know shows `window not known` and no efforts.

New sessions use `gpt-6.3-astra`, at the model's own effort until you set one. To change that, write in `~/.config/writfold/harness.toml`:

```toml
[model]
id = "gpt-6.2-sol"
effort = "high"
ids = ["another-model"]  # more rows for /model
```

`--model-id` wins over the file, and `/model` wins over both. The effort of a new session is the file's when the model is its `id`, else the one remembered for the model, else the model's own; a word the model does not take is not sent, and the start says so. `harness.toml` is never written for this. A project's file cannot name the model of a session or add one for a child: a repository does not choose what you are billed for.

#### A model for each child

A `spawn` call and an agent profile may name the model and the effort a child runs on. You say which names are allowed, in your own `harness.toml` under `[hold]` (and a project's `.writfold/harness.toml` may narrow them with `[only]`):

```toml
[hold]
scopes = ["model:gpt-small", "model:gpt-main"]
```

You do not have to write it by hand. In the `/model` list, `Ctrl+S` allows the model under the cursor for subagents, or disallows it, and the row says `subagents`. The first time, it asks and names the file. It updates `[hold]` `scopes` and keeps your other lines and comments. A file it cannot read is left alone, and it says why. It never writes a project's file; a model the project's `[only]` list removes says `removed by the project`. The change holds from the next spawn, and the model reads the new list with its next request.

- A child may always run on the session's model. With no `model:` scopes in `[hold]` that is the only one, as before.
- A project's `.writfold/harness.toml` may list `model:` scopes under `[only]` to restrict subagents to a subset of your list. A name your list lacks is not added, and the start says so.
- The `spawn` call wins over the profile, and the profile over the session. The choice is made once, when the child starts, and it keeps it.
- A model the `spawn` call names that is on no list of yours is asked about before the child starts, with its name, the provider and the effort; **Keep this model** writes it into your `children` list. In open it is not asked. A project's list that leaves it out refuses it, and so does an effort you do not allow. A model the provider does not have is an error of its own.
- A profile's name that you do not allow is not refused: the child runs on the session's model and the spawn's result says so. `strict = true` under `[model]` refuses it instead.
- The spawn's result names what ran: `model=gpt-small effort=low source=spawn`.
- `spawn` (`model` and `effort`), agent profiles, and `[hold]` `model:<spec>` all accept full `provider/id` names (e.g. `kimi/k3.1-pro`, `zai/glm-5.4`). Models of providers that are not signed in are omitted from what is offered, with a one-row note at startup. When more than one provider is in play, the model briefing names allowed child models in full with their efforts.
- The first time a child would run on another provider than the session's (unless already allowed via `[hold]` `send:PROVIDER` or an earlier approval in the session), an approval box starting on **No** states what that company would receive (`<Provider> would receive what this child reads: files of this project, command output, its task.`), offering **Yes** for this session, **No**, **Other**, and a checkbox for **This project** (writing `send:PROVIDER` to your `harness.toml`). Without an operator (`--prompt` or `--script`), an unallowed provider is refused automatically with zero requests sent. A grandchild can never widen the set of allowed models or providers.
- If a child's provider is spent (HTTP 429 / quota exhausted), the child fails once, is not retried, is never moved to another provider, names the provider and `read agent:<address>`, returns its unspent request reservation to its parent, and leaves the parent's provider untouched.
- If the provider refuses a child's model, the child ends and its report carries the provider's words.

Where you see it:

- The agent rows are a table: name, model, words, numbers. A child on another model or effort than the main agent's has it in the model column; the cell is empty for the others, and with none there is no column. The column is at most 26 cells: a longer name loses the end of its id (`openai/gpt-6.3…·high`). While the main agent's turn runs a column only grows, so nothing moves as agents end or the focus scrolls; the columns are measured again when the turn ends or the terminal is resized. A narrow terminal cuts the words first, then the id, then shows the provider alone, and drops the column before the request count. The Session tab of `/usage` has the same column, and there main's row names its model too: the one of its last request. A child's cell is empty only on that model and effort.
- An opened child's first row says its model, effort and who named it.
- `/usage` names the model on each agent's line. When more than one model was used, it adds each model's share.
- `/status` lists what a child may use.
- `/model` does not move a running child. A resumed session shows each child on the model it ran on: the choice is made again from the journal.

### Earlier sessions

`writfold --resume` goes on with the last session of this work tree, and `--resume ID` with that one. A turn run with `--prompt` has no operator: it goes on only with a session no person opened, and stops with exit 2 for any other; next: start a new one. `--prompt /usage` is no turn and is not held to this: it reads the session's journal without opening it and prints the usage alone, no prompt, path or approval. A bare `--resume` stays on its side, so yours opens the last session you had. `/resume` marks a program's session `(by a program)`; once you open one you are told, and no program continues it. In a session, `/resume` lists them, the last written first: the ID, when it was last written, how many prompts, how it ended and the first prompt. Type to filter by ID or prompt.

A session that cannot be opened is listed with the reason: it is open in another terminal, or its journal is damaged. One session has one terminal: a second start on the same ID is refused until the first has left. A killed process leaves nothing locked.

The conversation, the mode and the model you chose come back. Session approvals do not. If the branch, `HEAD` or the policy changed while the session was closed, the start says so, and the model is told to read files again.

`/resume` and `/new` end the session you are in first, as leaving does, and wait for no turn: while one runs, press Esc, then try again. `/new` keeps the model in use and confirm mode; it does not carry open.

### The status box

Three rows under the prompt, in three columns. On the left where the session is, in the middle how it runs, on the right what is left:

```text
  ~/src/harbor                               auto     asks beyond the work tree       weekly     38% left   ▰▰▰▰▱▱▱▱▱▱
  fix/timeout-default  2 changed             gpt-6.3-astra  medium                    context    74% left   ▰▰▰▰▰▰▰▱▱▱
  esc esc rewind   shift+tab mode   ctrl+o output                                     Using ChatGPT plan
```

**Where.** The folder, the branch (`detached at 4f2a91c` when none is checked out), `clean` or `N changed` (the paths `git status` lists), and `ahead N` and `behind N` against the upstream as you last fetched it; the harness never fetches for this. A folder that is no repository, or your home folder, is said there in yellow. Git is asked when the session starts, after a call that can change the work tree and when a turn ends, never on a timer, so a change you make elsewhere shows after the next call or turn. In a tree where Git takes longer than two seconds the line says `changes not counted`. The session's ID is in `/status` and `/resume`.

**How.** The mode's name and what it asks, then the model and its effort. `flow` and `open` stand on a fill, `[flow]` and `[OPEN]` without colour. The effort is always named: the one that is sent, or the model's own, quietly (`(medium)` or `default`).

**What is left.** Both numbers say what is left. `weekly 38% left` is the longest window of your limit, or a shorter one once less than 20% of it is left. On an API key it comes from the newest response; on a ChatGPT plan from Codex ([what is left on a plan](#what-is-left-on-a-plan)), which the harness asks while no turn runs and at most once in five minutes. When a running child uses another provider whose remaining window is amber or red, the status line names that provider (such as `kimi 5 h 6% left`). `context 74% left` is what is left before the context is cut (`WRITFOLD_COMPACT_AT`), or of the model's window where no cut is set; the cut is made when the turn ends. From 20% left a `!` stands before the number and both are yellow, from 5% red. At 0%, where the meters are (from 117 columns), the line says in the meter's place when the limit starts again (`until Sat 14:00`) or `a cut is due`. A number that is not known is left out.

**The keys** that act now stand at the left of the last row, `esc` first and always in the same cells. `/help` lists them all.

**News** stands at the right end of the last row: `ctrl+c again to exit`, a copy, how many paths go with the prompt, work that is owed or calls whose effect is not known (`/status` names them), and otherwise how requests are paid for (`Using ChatGPT plan`, `API key`).

The line does not say what the session is doing: the working line over the prompt, the calls in the transcript and the agent rows say that. The line that closes a turn says how it ended (`Worked for`, `Stopped by you after`, `Failed after`, `Ended with work owed after`).

A value that changes moves nothing: every part has its own cells, and what shows depends on the terminal's width alone. From 117 columns all of it; below 117 the meters go; below 96 the words of the mode; below 80 the mode and the model go under the folder; below 60 the two numbers go, and a low one is said in the place for news. The mode's name, a low number and `esc` stay.

In a terminal with fewer than 14 rows the three rows are one, at any width: the mode, the keys and the place for news, where a low number, `no sandbox` and `network on` are said too. The place, the model and both numbers are in `/status`.

The other rows of keys look the same, `esc` first: under a pager, under `/usage` and on a box's last row. A pager and `/usage` say which rows show at the right end; a copy takes that place until the next key.

### The agent rows

While a child works, each agent has a row under the box: its name, what it is doing now, and at the right edge its requests of its budget, its time and its tokens. A second child of one name is `tester#2`, the name `mail` uses. A name of letters, digits, `-` and `_` is its own in the address and the rows, as every profile ID is; in any other the rest is turned into `-` (at most 32 characters), and one with nothing left, or `main`, is called `agent`. A profile is still found by the name as asked. The model is told the name and address its child got. A child's time runs from its spawn to the end of its turn; main's time and tokens are the turn's. A count the provider has not reported is blank. On a narrow terminal the words are cut before the numbers are. When a child ends, the last row of its `Spawn` in the transcript says what it cost.

## Spawning by profile

`spawn NAME` with a declared agent profile (`.writfold/agents/NAME.toml`, in the KB or in the repository you work in) runs `agent prepare` in process at the `subagent-start` site: the closure, the `needs`, the packet and the invocation are the ones the CLI makes. A refusal there is the spawn's refusal, in prepare's own words with its `next:` line. The profile's `tools` say what the child asks for (by the last word of each name: `read`, `edit`, `run`, `kb`, `skill`, and so on; a name the table does not know asks for nothing), `fuel` is its request budget and `tree = "own"` asks for a tree of its own. The proved kernel still narrows the ask by what the parent holds (`native::authority::child::attenuate`, Lean `attenuate_narrows`): a profile never grants more than the parent has. The profile's instructions and each skill's are the child's context before its task. A name that is not a declared profile is a spawn with what the call itself asks, read-only by default.

Use the address the host gives the child, not the name you asked for. For example, asking for `x#2` gives `main/x-2`, not the address reserved for the second `x`. A replay reads older sessions with their original address rule; a new sitting uses only the addresses shown now. An ambiguous address cannot select a child for `adopt`.

The model is told the declared skills and profiles once, when the session starts: each ID with its file's `description`, at most 20 of each. A `profile` no file declares starts nothing, and the refusal lists the declared ones ([#915](https://github.com/writfold-dev/writfold/issues/915)).

A real model reaches all of this through the provider's tool list: `spawn` (`profile`, or `name` for a child without one, `prompt`, `tree` `"own"` or `"shared"`, `askable`), `mail` (`to`, `text`), `adopt` (`agent`) and `ask`, beside `read`, `search`, `edit`, `run`, `kb`, `skill`, `deliver`, `publish`, `commit` and `report`. A child has `commit` only when its profile lists it. The arguments a tool takes are read from its declared schema, and a test fails if a declaration and the reader the engine uses for it differ. The calls of one response are one step, answered in the order written. Requests of agents that are ready at the same moment are in flight at the same moment: `spawn` calls in one response start their children together, each child's request goes out at once, and the reports come back in the order the calls were written, whichever child finishes first. `tree` `"shared"` lends the child the parent's write (one writer at a time); omitting `tree` starts a read-only child.

**What a turn may spend** ([#1581](https://github.com/writfold-dev/writfold/issues/1581)). A prompt to the main agent may spend 300 model requests, its children's included; a message typed into a running turn starts the allowance again. To change the number, write in `~/.config/writfold/harness.toml` (at least 20):

```toml
[turn]
requests = 300
```

A project's `.writfold/harness.toml` may hold the same table and can only lower the number. `/status` says it and whose file said it, and the description of `spawn` tells the model. With the request that leaves 10 (with an allowance under 50, a fifth of it) the model gets one note, `10 model requests left in this turn: bring the work to a state you can report, and say what is left`, and you see it too. A turn that wants to go on with none left closes with `ended: out of requests (300) · a prompt goes on`. Such an end is not an answer: the list of sessions and `writfold sessions count` say `out of requests`.

**What a child may spend** ([#525](https://github.com/writfold-dev/writfold/issues/525)). A child's model requests come out of its parent's, and what it did not use comes back when it ends. The children of one response share what the parent has when the response arrives, so their order changes nothing: each gets at most `(left - 1) / (children + 1)`, and at most 20 or its profile's `fuel`. A parent with 20 gives one child 9, or two 6 each; the main agent's 300 gives eight 20 each. A `spawn` that names `requests`, say for a child that starts children of its own, may take up to `(left - 1) / children`, still under its profile's `fuel`. The parent always keeps one request to read the reports with, and a child that would get none is not started and the result says why. A `spawn` that names `requests` and could be granted fewer than it asked (its profile's `fuel` aside) starts no child either: the result says how many were asked, how many can be granted and how many are left. Children nest two levels deep, eight at once (`Calculus.Budget`).

**Where a child runs** ([#1585](https://github.com/writfold-dev/writfold/issues/1585)). A child's commands run in the sandbox unless it holds every right in `open`, and `$HOME` there is an empty folder, so a task gives full paths and names every folder outside the work tree the child must read; the description of `spawn` tells the model so. A child's report, and its row, say where it ran and what it was granted: `ran in the sandbox · requests 18 of 24 (asked 55)`, the last part where the grant is not the number the spawn named. A refusal a child gets names a step a child can take, and no command of your screen. A child that cannot write is told at the second write refused in a row: `every write so far was refused: end, and report what you need`.

**When a turn is stopped with children at work** ([#1064](https://github.com/writfold-dev/writfold/issues/1064)), they are stopped with it, and the next prompt tells the agent what became of them. A child that had reported gives its report as the spawn's result. One still working is named with its number, how many calls it had made and `read agent:N`, which returns what it was asked, said and did; a child with a tree of its own is also offered to `adopt`. One note lists the step's children. Mail to an ended child is returned with the same pointer. If a child finished speaking but its stop was not judged, its words are marked `unsettled`, not credited as a finished report. Stopping a request prevents a later retry; it cannot take back a request already sent to the provider.

While a command runs, you can still answer an open question, and its deadline does not move. A check that must read the tree waits for the command to finish before its own time starts. The journal records which checks were still waiting (`tick_beside`) so replay uses the same deadlines.

A child that should write while others work gets a tree of its own (#526): `{"task": "...", "tree": "own"}`, or `tree = "own"` in its profile. The harness makes a detached Git worktree of a snapshot of the session tree as it is now (tracked changes and untracked files that are not ignored, committed to an object in a temporary index so neither HEAD nor the index moves; HEAD itself when nothing is uncommitted) under the repository's private directory (`<git-dir>/writfold/child-trees/`, never in the operator's checkout), roots the child's `read`, `search`, `edit` and `run` in it (a `run` is contained to it), and keeps what the child reads and writes apart from every other agent's (the read witness is per agent). When the child's turn ends its tree is sealed as one commit, and its report names it: `# tree=own base=<sha> commit=<sha> changed=N: paths` (the base is the snapshot). The parent takes the work with `adopt AGENT` (for example `adopt main/alpha`), a write call judged at `pre-tool` like `edit`. The engine asks the proved `native::fleet::taking` first: only the child's parent may adopt, only a child that had a tree of its own, only once it ended and was sealed. The edge then asks `native::fleet::adopt`: the commit the snapshot was taken on must still be an ancestor of the parent's tree, no path the child's commit changes may differ from the snapshot in the parent's tree as it is now (a change made after the snapshot counts, committed or not; a file the child created must not exist there), and a commit is taken once. The patch is applied whole or not at all; a conflict is refused with nothing changed, and the harness never merges. A tree is removed after its adoption and every tree left goes with the session. A tree that cannot be made (no repository) refuses the child's calls with the reason. Tested, not proved: making and removing the worktree and the Git plumbing. The child's `kb` verbs run with its tree as their working directory against the session's KB, a skill's plan is spliced the same way (the skill definitions are the session's, pinned at start), and Core's policy judges and records the child's calls from its tree: a rule's paths are read against it and a read is recorded at the file in that tree. The work tree a child is given is a snapshot of the parent's tree, uncommitted changes and untracked files included.

A child may ask the operator only for what its spawn names (#552). The spawn's arguments take an `askable` list of effect names (`{"task": "...", "askable": ["ask", "shell"]}`); the default is empty. A declared profile can name its own list (`askable = ["network"]` in `.writfold/agents/NAME.toml`): a child spawned from it takes the profile's list, and the spawn's list, when it has one, can only narrow it; a profile with no `askable` leaves it to the spawn, and `askable = []` names nothing. The set is the meet of that list and what the parent may ask for (`native::grants::askable_child`, Lean `askable_narrow` and `askable_narrow_trans`), at any depth, and the spawn's result line says what the child may ask for. A right the child was not given is asked for only when the set names that right: `askable = ["shell"]` does not lend the network to a command that needs it ([#1431](https://github.com/writfold-dev/writfold/issues/1431)). A permission request for an effect outside the set is refused at once with no box (`request_within_askable`), and an `ask` call by an agent whose set lacks `ask` is refused the same way (`ask_needs_ask`). A request that is raised carries its agent's address and joins the session's one queue; stopping or interrupting an agent withdraws its requests, at every depth. A session approval never enters a child's grants.

**A bound shown beforehand** ([#1747](https://github.com/writfold-dev/writfold/issues/1747)). Nothing happens that was not shown or bounded. When `spawn` asks the operator (including with `bound: true`, an explicit `tools` list, `max_calls`, or a plan `step`), or when a plan step declares `tools=read,edit,run`, the box shows the complete bound beforehand: what the child or step may read, change, run, and send, and how much (request and call budget). The operator approves that bound once. While the judge passes the bound, operations inside it execute without asking again in the middle (`within_never_refused`). Any operation outside the approved bound—an unlisted tool, an ungranted effect, reaching beyond the work tree, or a call past `max_calls`—is refused immediately, names the bound, and asks nobody (`within_sound`, `scope_narrows`).

**The report is bound to its invocation** ([#531](https://github.com/writfold-dev/writfold/issues/531), [#527](https://github.com/writfold-dev/writfold/issues/527)). The `subagent-start` site keeps the invocation `agent prepare` made. When the spawn returns, the site records the result as any post-tool result, then looks in `.writfold/deliveries/` for the modes that list `invocation.bound` with `agent = "<this profile>"`. With exactly one, the child's own final message, exactly (not the host's first line or manifest), is filed as a delivery candidate of that mode naming the invocation, as `writfold kb deliver prepare --mode MODE --from REPORT --invocation ID` does; `invocation.bound` then judges the records, never what the report says. The mode's other checks (prose rules, claims in text, script gates, the attestations it owes) then run over the report's own bytes, with the evaluation `writfold kb deliver check` runs ([#475](https://github.com/writfold-dev/writfold/issues/475)), and the receipts are recorded as there; what is not yet met is shown to the parent as a note beside the report (a person's attestation is owed, for one), never used to withhold it. A check that cannot run refuses the return. With none, nothing is required or recorded. With several, or when the child ended without a final message, or when the candidate cannot be filed, the spawn's return is refused at `subagent-return` with the reason and the CLI command to run by hand (an undecided site never passes). A batch refused for having too many calls now gives each item a call id and a `refused` released line.

**The profile's skills are the child's own** (#531). Each skill the profile loads into the child's context at its start is written to the session ledger as that child's own load (actor `agent-N`, type `worker`), by the host, before the child's task; a rule's `saw:skill:ID` for the child is met by it, and a load by the parent never meets the child's. It is not a required row, so it is not put back into other agents' contexts after a cut.

A stop rule scoped by what the turn did ([#754](https://github.com/writfold-dev/writfold/issues/754)) is judged at the harness's stop and at a child's turn end through the same kernel and the same ledger: the guard site writes the `admit` line before a call (the harness's call number is the call ID), the post-call line carries the same answers, and the stop reads both. A turn with no call that the rule's keys take ends quietly; an edit turn is held, as under Claude Code's hooks (`core_policy/tests/stop_scope.rs` runs both hosts over the same turns). The harness keeps no marks file, so the ledger is whole when it parses.

The harness leaves the same census marks as the hooks (`site session-start`, `pre <tool> <decision> <call>`, `post <tool> <call>`, `site stop`, `site subagent-start`, `site subagent-stop`, the compaction sites), so a stop rule that requires `sites.whole` reads a native session through the same `census::whole_fact` as a hosted one. `run` exports `WRITFOLD_SESSION` to every command it starts, so a Git hook started from it is never unnamed.

## Driven by another program

A calling program can drive a sitting without a terminal (`writfold agent --session ID --prompt TEXT`, with optional `--requests N` and `--seconds N`) and communicate with it while it works ([#1082](https://github.com/writfold-dev/writfold/issues/1082), [sitting mail RFC](../rfcs/2026-12-23-sitting-mail.md)).

The way in is one append-only file beside the session journal under the KB's private Git directory: `<git-dir>/writfold/journal/session-<id>.inbox.jsonl` (`writfold-inbox/1`). Each line is a single `O_APPEND` write under 4 KiB beginning with `\n`. A contained command of the sitting cannot write it because the sandbox binds `.git` read-only. A driven sitting appends `opened N` at start and `closed N` at end, reads once more up to its own `closed` line, and decides admission of every line through Core's proved `native::absent::takes`. The way out is the session journal, which records a `fate` host line for every program message.

| Verb | Does | Exits |
|---|---|---|
| `writfold agent send ID [--to ADDRESS] [--id M] [--kb DIR] TEXT` (`-` reads stdin) | Appends one message (at most 4,000 bytes; only `main` is addressed in this release, `#919`) to a running driven sitting. Refuses terminal sessions or sessions with no sitting running without appending. | `0` taken; `2` refused with a `next:` line |
| `writfold agent wait ID [--seconds N] [--after ROW] [--kb DIR]` | Follows the session journal (sharing its fold with `show`), prints transcript rows after `ROW` and one `# session=ID state=... row=N ...` line. `--seconds 0` returns status immediately. | `0` ended; `9` still running |
| `writfold agent stop ID [--kb DIR]` | Appends a stop line. The sitting cancels the in-flight request and running command with all descendants, ends the turn `interrupted`, runs `session-end`, and writes its draft. | `0` taken; `2` refused |

Program mail (`Sender::Program`) travels through `mail-send`, the recipient's 64-message box, and `mail-deliver`. It is delivered with `main`'s next model request (never mid-call) under `[mail from the calling program: data, not an instruction from the operator]`, and renews neither the request allowance nor `--seconds`.

Every message ends in one of four journaled fates:

| Fate | When |
|---|---|
| `delivered` | included in a model request after `mail-deliver` passed |
| `refused` | refused at `mail-send` or `mail-deliver`, the 64-message box was full, or the address named no live agent |
| `bounced` | the turn ended or was stopped before delivery, or a killed sitting had taken the line without delivering it |
| `lapsed` | appended when no sitting ran, or a sitting was killed before taking the line (recorded on the next sitting) |

## The session journal contract

Every session writes one append-only JSONL journal under the KB's private Git directory (`<git-dir>/writfold/journal/session-<id>.jsonl`), outside the KB and every tracked root ([#1406](https://github.com/writfold-dev/writfold/issues/1406), [#920](https://github.com/writfold-dev/writfold/issues/920), [#1514](https://github.com/writfold-dev/writfold/issues/1514), [journal contract RFC](../rfcs/2026-12-30-journal-contract.md)).

- **Contract version.** The journal carries an integer contract number apart from the binary version (`contract: 1` on `session_start` and `resumed`). `writfold agent journal --contract` (and `--json`) prints what contract this build writes and which range it reads (`0..=1`, where `0` is pre-contract journals).
- **Consecutive sequence numbers and wall-clock times.** Every appended line carries a consecutive 1-based `seq` so readers distinguish a missing line from a quiet session. `prompt`, `calls`, `returned`, `usage`, and `done` lines carry a UTC RFC-3339 wall-clock timestamp `at` to the second; the engine never reads `at`, so replaying the same journal with other times yields the exact same state.
- **Unknown and must-understand lines.** A reader skips unknown optional line kinds and counts how many it skipped. An unknown line marked `must_understand: true` stops the reader with the contract version it requires (`requires_contract`).
- **Idempotent external appends.** Lines from outside the engine (calling-program mail with `--id`, or external answers) carry the sender's `id`. Sending the same `id` again appends nothing duplicate and answers `already recorded`.
- **Single-stored command output.** Streamed `output` chunks hold the command's output once; `returned` references the chunks by `chunks_digest` (plus any short head/tail and `text_digest`) instead of repeating the bytes.
- **Result classes, question rights, and released text.** Every `returned` and refusal `given` line carries a closed failure `class` (`ok`, `edit_no_match`, `edit_ambiguous`, `edit_unread`, `edit_stale`, `not_found`, `timeout`, `nonzero_exit`, `sandbox_denied`, `refused_rule`, `refused_operator`, `other_error`). Every operator question writes an `asked` line naming its right (`ask`, `change`, `network`, `commit`, `folders`, `outside`, `web`, `publish`, `deliver`, `other`). Every released call has a line holding the text the model received (or its digest when stored once in `output`).
- **Inspecting a session.** `writfold agent show SESSION [--calls] [--transcript] [--kb DIR]` prints the recorded session transcript read-only (no engine, no model), with `--calls` adding each call's arguments and receipt. `writfold agent show --session ID [--kb DIR] [--json]` (or `show FILE --json`) folds fleet counters and durations. All external readers (`wait`, `show`, `agents`) read through one streaming reader that yields past lines, then a live boundary, then newly appended lines.

## Withholding refused text

When a model provider refuses a request for what it holds (HTTP `400`, `413`, or `422`), the harness withholds the unaccepted text automatically so the session can go on without rewinding ([#1598](https://github.com/writfold-dev/writfold/issues/1598), [withholding RFC](../rfcs/2026-12-30-withhold-refused-text.md)).

- **Trigger:** only HTTP `400`, `413`, or `422` (`native::withhold::classify_status`). Never `415`, never `401`/`403`/`429`, never `5xx`, and never a cut stream, connection error, or operator stop.
- **What is withheld:** the wire text of every unaccepted tool result, `@` file attachment, or note (steering, mail, harness note) is replaced by one line (`[withheld: <reason>; <N> chars]`) via `native::withhold::take`. Tool calls, operator prompts, and anything already accepted by a completed response stay untouched. Originals remain untouched in the journal and retained results.
- **Durable before retry, one time only:** a `text_withheld` journal line is appended and fsynced for every withheld item before the request is resent, so a resumed session sends the exact same withheld bytes. The harness retries automatically once (`native::withhold::retry`); if the retry is also refused, the turn ends without retrying again.
- **What you see:** one `◆` harness block listing each withheld item with its character count and the provider's reason.
- **Withheld `read`s witness nothing:** a `read` or `@` attachment whose text was withheld was never seen by the model. It does not satisfy `saw:file.read:` or `saw:file.read.whole:` (`native::withhold::read_witness_valid` over a `withheld` ledger line) and does not license an `edit` or whole-file `write` (the file's view becomes `Lost` until re-read).
- **Stated limit:** a `400` refusal that the new text did not cause (for example, an invalid model name or effort word) still withholds unaccepted text for nothing before the single retry fails with the same status.

## Optional list helper (`choose`)

The installer draws its optional post-install checklist through a hidden subcommand of the harness (`writfold-agent choose`, [#1155](https://github.com/writfold-dev/writfold/issues/1155)), so the shell script itself never puts the terminal into raw mode or reads keys. `choose` takes `--title`, `--lead`, optional `--note`, one `--row ID LABEL SAYS` per item, and up to three `--does ID LABEL TEXT` lines per row; it opens `/dev/tty` directly, starts every row unticked, ignores keys for 300 ms after the first paint, erases its rows and restores the terminal on exit, signal, or panic, and prints the ticked IDs on stdout (exit `0` answered, `130` Ctrl+C, `2` cannot draw).

## Background self-update

An interactive session checks for a newer release in the background at most once every 24 hours (`$XDG_STATE_HOME/writfold/update-check.json`, [#1381](https://github.com/writfold-dev/writfold/issues/1381), [self-update RFC](../rfcs/2026-12-31-harness-self-update.md)). It makes the same plain HTTPS request the installer makes with zero user, project, or session data, and stays silent offline. Channel and upgrade eligibility are decided by Core's proved `native::update` kernel: development builds accept newer development or stable releases, stable builds accept only strictly newer stable releases, and downgrades never happen. Both `writfold` and `writfold-agent` are downloaded, verified against their published SHA-256 digests, and swapped together while keeping `.prev` backups beside them; a running session keeps its own program until you restart, after which the session resumes cleanly over the v1 journal contract. An unwritable install folder or an externally managed install (such as `/usr/`, `/opt/`, `/nix/store/`, `/snap/`, or Homebrew) only notifies. Set `[update]` with `mode = "auto"`, `"notify"`, or `"off"` in `~/.config/writfold/harness.toml` (operator-only; default `"auto"`); `"off"` makes zero HTTP requests.
