# Claude Code hooks

> **Status:** built in v0.3.0-dev.1; the plan position, the inbox, the behind-remote line and the re-injection after compaction were added on 12 November 2026 ([design §25](../writfold/kb-v1-design.md#25-deterministic-hooks-as-built)); the stale-citation line, guard rules and the Stop nudge built in v0.5.0-dev.1; a rule's `paths` and a stop rule's `repeat` built in v0.5.0-dev.3; rules naming `writfold:edit`, checked by `kb edit apply` itself, built in v0.5.0-dev.9 and removed with it on 21 November 2026. How a command is read (here-documents, wrappers, `git -C` and judging each command where it acts), `gates.met` over an empty set, `mode = "audit"`, the guard log and the session's mark built in v0.6.0-dev.1; `step.met` judging a step's deliveries, and the plan position's `candidate:` line, built in v0.6.0-dev.1. A gate whose `accept` leaves out waivers has no waiver route past a guard, and the session-start context says when no policy is configured, built in v0.6.0-dev.3. The delivery guard's routes, and its denials naming the repair, built in v0.6.0-dev.4. A current run per session and per work tree, the session's ID handed to later shell commands, and `resume <run> --here`, built in v0.6.0-dev.6 ([below](#the-current-run-per-session-and-per-work-tree)).

"Hook" here means a Claude Code hook: a command the harness runs at a session event. The plugin registers eight, and each one runs `writfold kb hook <event>` with the event's JSON on stdin. No hook calls a model. Only one asks Claude to continue: a `stop` [guard rule](#guard-rules), which you opt into, adds context at most once per session (or, with `repeat = "turn"`, once per user turn), and Claude Code continues the turn so Claude can act on it. Rules about what a run must contain (a reflection, a backfill) are not hooks; they are gates (run-record checks), on the [run-graph](run-graph.md) and [gates](gates.md) pages.

## What each hook does

| Claude Code event | Reads from the event | Writes | Prints | Timeout |
|---|---|---|---|---|
| `SessionStart` | `cwd`, `source`, `session_id` | the session's mark (local; from v0.6.0-dev.1, [below](#a-stop-that-requires-a-write-recipe)); one `export WRITFOLD_SESSION=<session_id>` line appended to the file Claude Code names in `CLAUDE_ENV_FILE`, when it names one (from v0.6.0-dev.6, [below](#the-current-run-per-session-and-per-work-tree)) | JSON `additionalContext`, built from local files and refs only: a behind-remote line; `brief` for the project inferred from `cwd` (budget 1,200 tokens); records the branch, the run's task or the repository name exactly (from v0.6.0-dev.11); a count of stale citations from the verdict cache and committed check receipts; the current run's handover packet (`resume --packet`, budget 500, from v0.6.0-dev.32); the plan position; an inbox of drafts, proposals and runs left without an evaluation. After a compaction (`source` `compact`), only the plan position. Fitted to 9,000 characters ([below](#what-session-start-injects)) | 30 s |
| `UserPromptSubmit` (from v0.6.0-dev.81, [#477](https://github.com/writfold-dev/writfold/issues/477)) | `prompt`, `cwd`, `session_id` | nothing | off unless the plugin's **prompt_lookup** option is a row count N. Then JSON `additionalContext`: `kb find` run for up to six terms of the prompt (identifier-like words first, then the longer plain ones; Core's own reading, no model call), at most N rows with their citations, headed as lookup results and not instructions; `the KB has nothing for: …` when there are none; `partial: …` when the 400 ms budget cut it | 10 s |
| `PreCompact` | `session_id`, `cwd`, `trigger` | the draft's place: repository, branch, worktree, HEAD, dirty count | plain-text instructions for the compaction summary: keep the task, decisions with reasons, what failed, open questions, the next step | 15 s |
| `PostCompact` | `session_id`, `compact_summary` | the draft's summary | nothing | 15 s |
| `Stop` | `session_id`, `last_assistant_message`, `stop_hook_active`, `cwd` | the draft's last message; the draft's `nudged` flag after a nudge | nothing, or JSON `additionalContext` from a `stop` [guard rule](#guard-rules), once per session or once per turn | 10 s |
| `SubagentStart` ([#720](https://github.com/writfold-dev/writfold/issues/720)) | `session_id`, `agent_id`, `agent_type`, `cwd` | nothing | `additionalContext` for the child: one line per enforcing `pre-tool-use` rule that can refuse a call of its type, each with a `next:`; nothing when none can (the host does not let a start be refused) | 10 s |
| `SubagentStop` ([#720](https://github.com/writfold-dev/writfold/issues/720)) | `session_id`, `agent_id`, `agent_type`, `stop_hook_active`, `cwd` | the child's block count under its id in the session's draft | `decision: "block"` with the reason, for a stop rule that names the child's type in `agents`, at most `limit` times for that child; the main agent's count and another child's are apart | 10 s |
| `SessionEnd` | `session_id`, `reason` | records the end in the draft; with no draft yet it makes one for any end but `settled` | nothing | Claude Code's 1.5 s |
| `PreToolUse` (matcher `^(Bash\|Edit\|Write\|MultiEdit\|NotebookEdit\|Read\|Skill\|Task\|Agent\|mcp__.*)$`: every tool the Claude Code binding can read; `Read`, `Skill`, `Task` and `Agent` since v0.6.0-dev.81) | `tool_name`, `tool_input`, `cwd`, `session_id` | where guard rules apply, one `pre <tool>` line in the session's local `.seen` file ([below](#tools-no-guard-saw)) | a deny or ask decision, or nothing | 10 s |
| `PostToolUse` (since v0.6.0-dev.11; matcher every tool from v0.6.0-dev.34, was `^(Bash\|mcp__.*)$`) | `tool_name`, `tool_input`, `cwd`, `session_id`, `agent_id` | reads the rule directories; where guard rules apply, one `post <tool>` line in the `.seen` file; when a rule there requires [`saw:`](#what-the-harness-reported-saw), appends one line to the session's ledger; opens the index only when a delivery guard is configured and the call matches a route or command | with the delivery guard, after a call that carried a postable candidate's bytes, `additionalContext`: `writfold: if <command> posted it, record the post: writfold kb deliver posted <id> --ref URL --by WHO`; otherwise nothing | 10 s |
| `PostToolUseFailure` ([#765](https://github.com/writfold-dev/writfold/issues/765), matcher every tool) | `tool_name`, `tool_input`, `tool_use_id`, `error`, `is_interrupt`, `cwd`, `session_id` | where guard rules apply, one `fail <tool> <call>` mark; writes no ledger line (a failed call is no load and meets no `saw:`), decides nothing; where a write rule has `paths`, reports the files a failed shell call wrote ([below](#files-a-shell-call-wrote)), on stderr only |

The session-start context begins like this (real output, shortened):

```text
Writfold KB brief (`writfold kb brief`). Rows end in their source; a ! flag marks a row whose source is not fresh.
project project:harbor [build] Harbor status @harbor/STATUS.md:2
run run-20261112T211025Z-7fe148 [open] Retry ledger connections (checkpoint 2026-11-12T21:10:45Z) @runs/run-…/checkpoint.md:6
  note: Retry applied in ledger.rs and audit.rs; unit satisfied; PR comment ready. Next: commit and post. @runs/run-…/checkpoint.md:8
…
Current run (`writfold kb resume`):
run run-20261112T211025Z-7fe148 [open] Retry ledger connections @runs/run-…/manifest.json:8 !current
```

So a session starts with the project's state and the run's gates, receipts and last checkpoint in context, with no tool call.

## What session start injects

Each part is printed only when it has something to say, in this order:

1. **Behind remote.** One line when the KB clone's branch is behind its upstream: `KB is 2 commits behind origin/main (last fetched 2026-11-10T19:00:00Z, 5h ago)`. It compares `HEAD`'s branch with its configured upstream using local refs only (one `git for-each-ref`), and never fetches, so it reports what the clone last fetched. The fetch time is the newest `FETCH_HEAD`. Nothing is printed when the branch is up to date or only ahead, has no upstream, its upstream is gone, or `HEAD` is detached.
1. **Held here only** (built in v0.6.0-dev.38, [#243](https://github.com/writfold-dev/writfold/issues/243)). One line when the clone holds KB records that are on no other machine: `KB has 3 commits not on origin/main and 4 uncommitted files (2 run directories never committed); they exist on this machine only until you commit and push. Oldest: run-20261102T080000Z-aaaaaa, created 2026-11-02.` A branch with no upstream, in a clone that has a remote, gets `KB branch tracks no upstream: its commits … exist on this machine only until you push it (git push -u).` Nothing is printed when everything is on the upstream, when the clone has no remote at all, or when Git cannot be read (a detached `HEAD`, no commit yet): it says what it can tell and stays silent otherwise. One `git status --porcelain=v2 --branch` under the Git budget, local refs only; no push time is claimed, because Git keeps none that every clone has. The same fact is the requirement `kb.published` ([below](#guard-rules)). A reader on another machine sees the other end of the same fault as `!dangling` (#239).
2. **Brief**, as before, for the project `brief` infers from `cwd` ([kb-layout](kb-layout.md#which-project-a-brief-is-for)). From v0.6.0-dev.53 a session that starts inside the KB but in no project directory, such as the root of a repository that is its own KB, gets the KB-wide brief as an answer rather than `no-home` ([#328](https://github.com/writfold-dev/writfold/issues/328)). From v0.6.0-dev.59 a KB-wide brief starts with a `kb . KB-wide brief: N project(s)` row, and every brief lists the open runs besides the newest, up to five, counting the rest in a note ([#339](https://github.com/writfold-dev/writfold/issues/339)).
   **Named here** (built in v0.6.0-dev.11, [#26](https://github.com/writfold-dev/writfold/issues/26)): up to five records that the session's surroundings already name, each with what named it. The names are the ticket-shaped words of the working repository's branch (`feature/hbr-101-flush` gives `HBR-101`) and of the current run's task, and the working repository's directory name. Each is looked up in `find`'s `exact` tier only (an ID, a ticket, a typed ID, an alias or an asset locator), so a name that is no record adds nothing and nothing is ranked. It reads the `HEAD` file and the index `brief` has just refreshed; it spawns nothing.

   ```text
   Named here (exact matches for the branch, the run's task and the repository; `writfold kb find NAME` for more):
   ticket HBR-101 [in-progress] Slow ledger flush at month end @ktlo/2026/hbr-101-slow-ledger-flush.md:5 (named by branch feature/hbr-101-month-end)
     linked: concerns harbor-api @ktlo/2026/hbr-101-slow-ledger-flush.md:4
     linked: concerns harbor-db @ktlo/2026/hbr-101-slow-ledger-flush.md:4
     linked: promoted-to project:harbor @ktlo/2026/hbr-101-slow-ledger-flush.md:10
     linked: +2 more (writfold kb context HBR-101)
   Project here: harbor (`writfold kb find --context project=harbor TEXT` lists its names first)
   ```

   From v0.6.0-dev.32 ([#25](https://github.com/writfold-dev/writfold/issues/25)): when the working directory names a project (as `brief` infers it), the part ends with a `Project here:` line naming the `find --context` flag that orders the session's later lookups, and it is shown even when no name is a record. A name that resolves to several records lists that project's first (the proved `find::context_order`), and each row carries at most three `linked:` lines, its edges out then in, with `+N more` (`find::neighbours`). The part is still the first cut under the 9,000-character limit.

3. **Stale citations.** One line counting the citations that were not fresh when `writfold kb stale` last ran, worst first: ``Citations: 1 gone, 2 changed, 2 moved, 1 expired as of the last `writfold kb stale```. It reads the verdict cache in the local index and, from v0.6.0-dev.13, the KB's committed [check receipts](checkers.md#sharing-verdicts-check-receipts) the way `stale --cached` does, so a `gone` checked on another machine is counted before any local check; the line adds `(N read from committed check receipts)` when some were ([#35](https://github.com/writfold-dev/writfold/issues/35)). No other repository is read and nothing is spawned, so a source that moved since then is not counted until `stale` runs again. Nothing is printed when the cache is empty or every cached verdict is fresh. When a kind is declared `checked` and its checker is not on `PATH`, a second line names it (``Checkers not on PATH: writfold-check-acme-src (kind src); …``); finding it is a `PATH` lookup, and no checker is ever run by a hook ([checkers](checkers.md), built in v0.5.0-dev.2).
4. **Current run**, when this session, its work tree or the clone has a current run ([below](#the-current-run-per-session-and-per-work-tree)). From v0.6.0-dev.32 it is the run's handover packet, `resume --packet` word for word at a budget of 500 tokens ([#123](https://github.com/writfold-dev/writfold/issues/123)): required rows first, a note for each required or optional row that did not fit, and its trailer's `required_omitted` and `packet=complete|partial` (partial too while the run holds files Writfold does not read), the same words `resume --packet` and its `--json` give.
5. **Plan position**, when the current run has a plan: the current step and what it still owes, with its `next:` line, plus any done step that has gone `!stale`. The lines are taken from `plan status`:

   ```text
   Plan position (`writfold kb plan status`) for run run-20261101T090000Z-a1b2c3: step 1/2
   step change#1/implement [current] owes: unit [open] @runs/run-…/plan/splice-change.1.json:1
     next: writfold kb gate run unit
   ```

   A plan whose steps are all closed is one `complete` line. A current step that owes a delivery (built in v0.6.0-dev.1) also carries its `candidate:` line, cut from `plan status` like the rest:

   ```text
   step two#1/first [current] owes: deliver:pr-comment [failed] @runs/run-…/plan/splice-two.1.json:1
     candidate: 20261111T000100Z-8b075e [blocked] owes references.denied [failed] @runs/run-…/deliveries/20261111T000100Z-8b075e/candidate.md:1
     next: edit runs/run-…/deliveries/20261111T000100Z-8b075e/candidate.md (line 3: internal-host), then: writfold kb deliver check 20261111T000100Z-8b075e
   ```

   A candidate with a post record also carries its `posted:` line, and a met delivery on a step without `posted:<mode>` a `note:` that nothing records the post (built in v0.6.0-dev.4; [run-graph](run-graph.md#postedmode-holding-the-step-until-the-post-is-recorded)).
6. **Inbox**: what is waiting on someone, all of it local:

   ```text
   Inbox (local only; nothing here is in the KB until confirmed or accepted):
   draft s-5 2026-11-11T00:00:00Z run=run-… Batched the writes.
   proposal b40d509b47d83426 2026-11-11T00:00:00Z run=run-… ticket HBR-140: Replay is slow after a restart
     review: writfold kb proposals show ID (accept only when the user asks)
   unevaluated run-… session s-5 ended 2026-11-11T00:00:00Z (prompt_input_exit): change#1/reflect is not done
     next: writfold kb plan status --run RUN, then its reflect step (the writfold:evaluate skill)
   ```

   A draft or proposal is listed here unless its row is in the `resume` text actually injected. `resume` is cut by its 500-token budget (and, in principle, by the 9,000-character cut below), so a busy run's own drafts and proposals can appear here rather than there; none is left out of both. Up to three lines of each kind are shown, then `(+N more …)`.

**Runs left without an evaluation.** Writfold knows a session ended only from its draft, which `SessionEnd` marks as ended. The draft's last update is then the end time. The session's run is listed when all three hold:

- the run is open;
- its newest checkpoint entry is older than the session's end, or it has none;
- its plan has a step named `reflect`, and the last such step is neither done nor skipped. The step's own name is compared, not its path, so a required end step (`reflect#3/reflect`) and one spliced under another step (`fix#1/implement/reflect#1/reflect`) both count.

All three are read from files: the run's manifest and sidecar, `checkpoint.md` and the plan's event files. The answer never depends on a model. A run is not listed if its draft was confirmed or deleted, if no `SessionEnd` ran, or if its plan has no `reflect` step.

**After compaction.** `SessionStart` fires again with `source` `compact`. The earlier context was summarised by the compaction, not dropped, so the brief is not sent again. Only the plan position is re-injected, as one block headed `Plan position after compaction`, because the exact step and its owed gates are what a summary is most likely to blur. With no current run, or a run without a plan, nothing is printed.

**The 9,000-character cut.** When the parts together exceed 9,000 characters, they are cut in this order: the named records first, then the brief, then the current run, the inbox, the stale-citations line, the behind-remote line, and the plan position, the one required part, last (from v0.6.0-dev.32; before, the plan position went before the stale and behind lines). The parts are kept whole from the last of that list backwards while they fit, which is the proved `packet::cut` (the longest prefix within the budget). The first that does not fit is cut at a line, with a `[… cut to fit the session-start limit …]` marker, and the rest are left out. When anything is cut, 240 characters are kept back for a last line that says what was cut and whether the plan position was: `[session start cut to 9000 characters: cut at a line: brief; left out: named; the plan position is whole]`, or `… the plan position was cut; run writfold kb plan status]` (`packet::required_omitted`, [#123](https://github.com/writfold-dev/writfold/issues/123)). Nothing is left out silently.

**Cost.** One Git spawn for the behind-remote line and one for the held-here line (from v0.6.0-dev.38), on top of those the verbs already make. From v0.6.0-dev.1 the first start of a session also takes its mark (one `git status`, one `ls-tree` and hashing the dirty files): measured on 16 November 2026 on a scratch copy of the fixture KB with three dirty files, about 26 ms a call with a mark against 17 to 19 ms for v0.5.0-dev.9 (30 calls, two rounds); a resume or a compaction finds the mark and writes nothing. On the fixture KB with a plan and an upstream, the in-process release build took about 41 ms at start (the gates are judged twice, once by `resume` and once by `plan status`) and about 11 ms after a compaction. That is well inside the 30 s timeout.

**A deadline below the timeout** (built in v0.6.0-dev.15, [#69](https://github.com/writfold-dev/writfold/issues/69)). The brief is the first read of the index, and on a fresh clone, or once after an upgrade that changes the index schema, that read builds the index: about a minute on a generated 50,000-file KB (63 s, 21 November 2026, release build), seconds on a few thousand files. Session start waits for the brief at most 20 s (`WRITFOLD_HOOK_DEADLINE_MS` overrides it), below the plugin's 30 s hook timeout. Past the deadline it injects only what needs no index (the behind-remote line and the inbox) and one line: `index not built yet: run writfold kb index rebuild, then writfold kb brief`. The build it started is abandoned when the hook exits; nothing half-built is published, and no process is left running. From v0.6.0-dev.90.3 ([#1226](https://github.com/writfold-dev/writfold/issues/1226)) a hook builds no index at all, since a large KB's build never ended within the deadline: without an index it says `Writfold KB brief: not read, there is no index yet, and a hook builds none: \`writfold kb brief\` to look`, and the first command builds it. While another process builds, the hook waits half a second and says `the index is being built by pid N (build, S s)`. The deadline remains for a brief that is slow for another reason, and its line now reads `the brief was not read in time: run writfold kb brief`: with one builder at a time, `index rebuild` run by each of many agents would build as many times, one after the other. The guard's hooks follow the same rule: a rule that needs a fact of the KB and finds no index, or one being built, cannot read it, and an unread fact takes the rule's action (`cannot read the KB (index: …)`), as any unreadable KB does; the call is never let through for it.

### Which line asks for something, and who holds it

Advice that is always there is not read, so every line the packet prints either orients (states where things are; asks for nothing) or asks for something that a rule, gate or site holds ([#729](https://github.com/writfold-dev/writfold/issues/729)). A line that asked for something nobody held was cut or turned into a statement:

| Line | Prints when | What it asks | Held by |
|---|---|---|---|
| Behind remote | the branch lags its upstream | nothing now (`; run git pull` was cut) | orients |
| Unpublished records | the clone holds records on no other machine | commit and push | `kb.published` as a rule's requirement |
| Brief and `named here` | always, when the KB has a brief | nothing (the `!` flag note states a flag's meaning; it no longer says to re-check) | orients |
| Stale citations | the verdict cache holds a non-fresh verdict | nothing now (`; run it to re-check` was cut) | orients; a gate that cites decides staleness where it matters |
| Checkers not on `PATH` | a declared checker is absent | nothing | orients; `kb check` lists it |
| Definitions with errors, `policy: none configured` | a definition did not load, or no policy exists | `kb lint` | the rule or gate it names is not guarding; `required` in `.writfold/guards.toml` holds a rule |
| Current run | a run is current | nothing; its draft and proposal rows carry `resume`'s own `confirm:` and `accept` commands, which name an action for a person to choose | orients; not changed here (an issue if they are to be cut) |
| Plan position and its `next:` | the run has a plan | the next gate or step | `step.met` and `gates.met` at stop and at commit |
| Inbox: drafts | a session left a draft | nothing now (`confirm:` was cut) | orients |

## Who said it under hooks

Every statement, waiver, skip, cover row, and decision acceptance records its `author` (`model`, `operator`, or `unwitnessed`) from the host's witness, never from `--by`.

- A command that runs inside a Claude Code session exports `WRITFOLD_SESSION`, so Core records it as `model` (witness `marker`).
- A command that a person runs in their own shell under Claude Code's hooks has no harness witness, so Core records it as `unwitnessed` (witness `none`). Under hooks a person's statement is `unwitnessed`, never `operator`.
- By default (`default_takes`), only a witnessed `operator` (an answer on the native harness's confirmation box, or a typed `/kb` statement in the native harness) can waive a gate, skip a plan step, mark a checklist item `not-applicable`, or accept a decision.
- A project working under Claude Code's hooks opts into `unwitnessed` statements per file with one line: `waived_from = ["operator", "unwitnessed"]` in `.writfold/gates/<id>.toml`, `skipped_from = ["operator", "unwitnessed"]` in `.writfold/plans/required.toml`, or `accepted_from = ["operator", "unwitnessed"]` in `.writfold/kb.toml`. `writfold kb policy` lists each such line under `left-open`. Existing accepted decisions from before authorship was recorded are kept once by `writfold kb migrate` in `.writfold/kept-acceptances.json`.
| Inbox: proposals, `review:` | a proposal waits | review; accept only when the user asks | kept as a prohibition; `kb guard check` with a rule `commands = ["writfold kb proposals accept"]`, `action = "ask"` holds it |
| Inbox: blocked turns, `next:` | a stop rule blocked a turn | meet the rule's requirement | the stop rule that blocked it |
| Inbox: unevaluated runs, `next:` | an ended session left its `reflect` step open | the evaluation | the plan's `reflect` step, held by `step.met` at stop |
| `the brief was not read in time` (`index not built yet` before v0.6.0-dev.90.3), `not read, there is no index yet` | the brief could not be read in time, or there is no index | `writfold kb brief` | none: the packet could not be built; the line is the failure |

Packet size on the fixture KB (the sum of the `hook-session-start*.txt` goldens): 18,864 bytes before, 18,720 after.

## Failing open

Every hook always exits 0. An unknown event, empty or malformed input, no KB, a KB outside Git, no Git, a missing or unsafe `session_id`, or an error inside a verb leaves stdout empty and writes one `writfold kb hook: <why>` line to stderr, which Claude Code keeps out of the context.

Each registered command is guarded, so a machine without the binary sees nothing at all:

```sh
command -v writfold >/dev/null 2>&1 || exit 0; exec writfold kb hook session-start
```

The consequence: hooks are best effort. They may not fire (an interrupt, a crash, another harness), they time out open, and Claude Code can change them. Nothing in Writfold depends on a hook having run.

**Two places, two rules.** For guards, what happens *before* a rule matches is separate from what happens *after*:

- **Before a rule matches** (no KB, input that is not an event, a rule file that does not parse, the binary missing), the call passes by default: the guard site's **posture** is `open`. This is a declared exemption, never an implied one (law S, `Calculus.open_is_declared`).
- **After a rule matched**, a requirement that cannot be judged never lets the call through: an unknown fact takes the rule's action (`Calculus.unknown_never_passes`, linked to `guard::decide`).

**Choosing another posture** (built in v0.6.0-dev.30, [#184](https://github.com/writfold-dev/writfold/issues/184)). `.writfold/guards.toml` declares what an event the site cannot decide gets, and which rules must load:

```toml
# .writfold/guards.toml
schema = "writfold-guard-site/1"
posture = "deny"                     # open (default) | ask | deny
required = ["commit-needs-gates"]    # rule ids that must load
```

An event is **undecided** when the input is not an event, there is no KB, the site file does not parse, a rule file or the rule directory cannot be read or parsed, a required rule did not load, or the hook has not decided by its deadline (8 s, `WRITFOLD_HOOK_DEADLINE_MS`, below the plugin's 10 s timeout; session start shares the variable with its own 20 s default). Under `open` it passes as before, except that a rule that matched the call and did not read its facts by the deadline takes its action ([the hook's deadline](#guard-rules), from v0.6.0-dev.91.1). Under `ask` or `deny` it gets that decision, and the reason names the cause and the way out:

```text
writfold guard (posture deny; a guard, not enforcement): could not decide: .writfold/guards/commit.toml:5:12: unknown requirement "gates.mett"; fix it (writfold kb lint), or a person sets posture = "open" in .writfold/guards.toml
```

A judged decision is the same under every posture: the posture only reads what the rules could not decide (`judged_unchanged`, `posture_only_narrows`, proved in `proofs/Writfold/Site.lean`). With `ask`, a person approves each call while a rule is broken; with `deny`, the session is wedged until the file is fixed outside it. That is the choice the key makes.

The registration has a posture too, because a KB that cannot be found cannot say what its own is: `kb hook pre-tool-use --posture deny`, `guard check --posture deny`, or the plugin's **posture** option. The effective posture is the stricter of the two (`site::stricter`). With the plugin option set to `ask` or `deny`, the PreToolUse command also answers for a `writfold` that could not ([below](#a-hook-that-died)).

**A member nobody read** ([#715](https://github.com/writfold-dev/writfold/issues/715), proved as `guard::call::with_left`, `Calculus.Site.withLeft`). Where some rule in view names commands, a call with a member the reader left (`bash -c "$CMD"`, `eval "$X"`, a substitution it could not follow, `ssh host make`) is undecided under `ask` or `deny`, and gets the posture's decision with the member named: `not decided: bash -c $CMD runs its arguments, and rules here name commands; next: write the command out, or ask the operator`. Under `open` nothing changes, and a rule's own refusal is kept whatever was left. **The cost:** under a closed posture a command built from a variable is asked or refused wherever a rule names commands, so a team that closes the posture writes such commands out. A valued flag is a doubt, not a miss: `gh pr create --draft=false` under `command_lacks = ["--draft"]` keeps the rule (and the refusal says `"--draft=false" has a value`); a list entry may carry its value (`"--draft=true"`) and then names exactly that word.

`kb lint` checks the site file, reports a required rule that is not defined (`ref.undefined`) and warns about one in audit mode (`policy.required-audit`: it never decides a call). `kb policy` lists the file and counts it in the policy identity. A delivery guard configuration (`.writfold/deliveries/guard.toml`) that does not parse still passes with a note under every posture; it is not in the undecided list.

**A missing binary at session start.** The `SessionStart` registration prints one line, `{"systemMessage": …}`, when `writfold` is not on `PATH`: that the session is not guarded, and the install command. Claude Code shows `systemMessage` to the operator as a warning and does not add it to the model's context (plain stdout of `SessionStart` would be added to it, so the line is JSON). It exits 0 under every posture and blocks nothing; under `ask` or `deny` the PreToolUse command above still exits 2. Checked against https://code.claude.com/docs/en/hooks on 19 December 2026 (the `systemMessage` universal field; `additionalContext` is the field that reaches the model).

What the binary cannot close: a hook that is killed or never scheduled (under a closed posture the plugin's command answers for a [hook that died](#a-hook-that-died)), a harness that does not run hooks, and a call the harness does not show a hook. See the [limits](assurance.md#limits).

## Checkpoint drafts

The compaction, stop and session-end hooks keep one draft per session: the compaction summary, else the last assistant message, plus where the work was. A draft is a JSON file in the KB's Git directory under `writfold/drafts/`. It is local, never committed, and gone with the clone.

`resume` and the session-start context list drafts with a `!draft` flag and their session ID. To keep one as a checkpoint entry:

```text
$ writfold kb checkpoint --from-draft s-demo
checkpoint 2026-11-12T21:47:41Z entry 3 of 3 @runs/run-…/checkpoint.md:10
  note: Retry is applied and the PR comment is ready. Next: commit and post. @runs/run-…/checkpoint.md:12
  note: (draft from session s-demo) @runs/run-…/checkpoint.md:14
# note: draft s-demo confirmed and removed
# note: written to the work tree; commit it to share it
```

(The run's rows are left out.) The entry goes through the normal write path, and the draft is removed only after the entry is published. Add `--run ID` to choose the run. A draft with no text yet is refused. There is no discard command: delete the file.

## The guards

`PreToolUse` runs two optional guards, in this order. Each is a guard, not enforcement: it sees only the calls the harness shows it, reads a command line rather than running it, and passes anything it is not configured for.

1. The delivery guard, off unless the KB has `.writfold/deliveries/guard.toml`. Its denial wins. A **route** (built in v0.6.0-dev.4) names a posting command or tool, the delivery mode it posts and where its body is (`"git commit: mode=commit-message body=-m,--message file=-F,--file"`, `"mcp__slack__post_message: mode=slack-summary field=text"`): the call passes only when a ready, live, not yet posted candidate of that mode holds exactly the bytes, and a body it cannot read is denied, including a relative body file after `cd`, `pushd`, `git -C` or a `GIT_DIR`/`GIT_WORK_TREE` setting. A listed `commands` or `tools` entry keeps the lenient rule (unread bytes pass when every live candidate is ready). Each denial names the repair, usually the checked file to post. The configuration, the unread causes and every denial are in [delivery-modes](delivery-modes.md#the-guard); [`deliver match`](delivery-modes.md#outside-the-hook-deliver-match) asks the same question outside the hook.
2. Guard rules, off unless a `.writfold/guards/` directory applies ([below](#guard-rules)).

## Guard rules

A guard rule refuses a named command or tool until facts about the run hold: for example, no `git commit` until the run's gates are met. Each rule is one file, `.writfold/guards/<id>.toml`, in the gate definitions' small TOML subset, with unknown keys refused. A rule in the KB root applies to every project. A rule in a repository applies only under that repository: the hook takes the nearest `.writfold/guards/` at or above the event's `cwd`, found by walking the filesystem, not by asking Git.

The harness judges a call of its [`kb` tool](harness.md#the-kb-tool) as the command it stands for, so one rule covers both hosts: `commands = ["writfold kb record decision"]` with `require = ["never"]` and `action = "ask"` asks before a decision is recorded, from a shell under Claude Code and from the tool in the harness.

```toml
# .writfold/guards/commit-needs-gates.toml
schema = "writfold-guard-rule/1"
id = "commit-needs-gates"
event = "pre-tool-use"
commands = ["git commit", "git push"]
tools = []
repos = ["*", "!dotfiles"]
require = ["run.current", "gates.met"]
action = "deny"
description = "commit only when the run's gates are met"
```

| Key | Meaning |
|---|---|
| `id` | a slug equal to the file name |
| `event` | `pre-tool-use`, or `stop` (the nudge below) |
| `commands` | the first words of a simple command, compared whole word by whole word once wrappers and `git`'s global options are set aside: `git commit` matches `git commit -m x`, `cargo test && git commit`, `FOO=1 git commit`, `sudo git commit` and `git -C ../api commit`, but not `echo "git commit"`, a here-document's body, `git commit-tree` or `git commit --help` ([how a command is read](#how-a-command-is-read)) |
| `command_has`, `command_lacks` | optional, with `commands` only (built in v0.6.0-dev.72, [#397](https://github.com/writfold-dev/writfold/issues/397), [below](#words-after-the-command-command_has-and-command_lacks)): words the matched command must hold, or must not hold, for the rule to judge it. A word that holds an expansion is not read, and a word that is not read keeps the rule |
| `tools` | tool names, such as `Edit` or `mcp__slack__post_message`; a name ending in `*` takes every tool whose name begins with the rest (`mcp__forge__*`, built in v0.6.0-dev.72). A `*` anywhere else is refused |
| `paths` | optional globs over the file a tool call edits, with `!` exclusions (built in v0.5.0-dev.3, [below](#paths)); only with `tools`, refused with `commands` |
| `repos` | optional repository names ([how a repository is named](#how-repos-names-a-repository)), with `*` and `!` exclusions; default every repository. The repository is the one the matched command acts on ([below](#how-a-command-is-read)). A rule with `repos` is skipped outside a repository. `@declared` (and `!@declared`, built in v0.6.0-dev.39, [#248](https://github.com/writfold-dev/writfold/issues/248)) takes a repository exactly when some remote of it is at a URL declared in `.writfold/repos/` ([declared repositories](stores.md)): a scratch clone of a gist, a fork at another URL and a clone with no remote are not taken. Remotes or declarations that cannot be read are a doubt, which keeps the rule (`account::search`, `guard::applies`). A name may not start with `@` |
| `require` | one or more of the fixed requirements below, or `saw:` requirements ([below](#what-the-harness-reported-saw)); anything else is refused |
| `action` | `deny` or `ask` for a `pre-tool-use` rule (with `ask` Claude Code asks the user); `block` for a `stop` rule that ends the turn ([below](#a-stop-rule-that-blocks)) |
| `limit` | a blocking `stop` rule only: how many times a turn it may block, 1 (the default) to 8 |
| `description` | shown first in the reason |
| `repeat` | `stop` rules only: `session` (the default) or `turn` ([below](#the-stop-nudge)) |
| `agents` | optional actor-type patterns with `*` and `!` exclusions, `main` for the main conversation; on a `pre-tool-use` rule the actors whose calls it judges (default every actor), on a `stop` rule the actors whose stops it judges (default the main agent only, [#720](https://github.com/writfold-dev/writfold/issues/720); a child's turn is continued at most `limit` times, counted per child); `kb lint` warns (`rule.child-stop-run`) when such a rule requires something about the turn as a whole (`gates.met`, `step.met`, `step.settled`, `plan.fresh`), which a child may not be able to meet (built in v0.6.0-dev.36, [below](#what-the-harness-reported-saw)) |
| `kinds` | `pre-tool-use` rules only (built in v0.6.0-dev.81, [#476](https://github.com/writfold-dev/writfold/issues/476)): kinds of effect, from `read`, `write`, `shell`, `skill`, `spawn`, `tool`. With no `tools`, the rule judges every call of those kinds under any host whose binding reports them (Claude Code, the Writfold harness's `native` binding, a binding file); with `tools`, a call must be both. Not beside `commands`. A host that did not report the call's kind keeps the rule: never a quiet pass (`kind_scope_keeps_doubt`). `kb lint` warns about `tools = ["Edit", "Write"]` where `kinds = ["write"]` says the same |
| `spawns` | `pre-tool-use` rules only (built in v0.6.0-dev.39, [#250](https://github.com/writfold-dev/writfold/issues/250)): agent-type patterns, `*` and `!` as in `repos`. The rule judges a spawn (Claude Code's `Task` or `Agent` tool, when `tools` is not given) whose `subagent_type` they take; a spawn that does not tell its type keeps the rule |
| `saw_since` | a rule that requires `saw:` only: `cut` (the default: since the context was last cut) or `session` (the whole session) |
| `saw_by` | a rule that requires `saw:` only: `actor` (the default: the judged actor's own events) or `session` (anyone's in the session) |
| `mode` | `enforce` (the default) or `audit`, which judges and logs the rule without deciding the call (on a `stop` rule, without deciding the turn: built in v0.6.0-dev.81, [#508](https://github.com/writfold-dev/writfold/issues/508)) ([below](#trying-a-rule-audit-mode); built in v0.6.0-dev.1). Any other value is refused |

| Requirement | Met when |
|---|---|
| `run.current` | the current run [of this session and work tree](#the-current-run-per-session-and-per-work-tree) is a run in the KB, and that run is open. The session's own pointer decides first, then the pointer of the work tree the command acts in, then the clone's shared pointer; a closed or missing run at the deciding pointer is not met and is never skipped for a less specific pointer |
| `gates.met` | the run owes at least one gate for this repository, every gate it owes is satisfied, attested or waived, as `gate status` judges it (a plan narrows it to the plan's gates), and no receipt, statement or definition is invalid. A waiver counts unless the gate's own [`accept`](gates.md#which-standings-meet-a-gate-accept) leaves waivers out (then this is the per-gate standing set: `accept = ["satisfied"]` refuses a waiver for that gate here as in `gate status`), and so does a [checklist](gates.md) whose required items are all covered `supported` or `not-applicable`: it is attested. **An empty set is not met** (built in v0.6.0-dev.1): with no gate defined for the repository, or a plan whose steps name none, the rule takes its action with `no gate is owed here: none is defined for <repo>; gates.met is not met by an empty set; next: define .writfold/gates/<id>.toml, or leave this repository out of the rule with repos`. A delivery a step owes (`deliver:<mode>`, built in v0.6.0-dev.1) is neither owed nor counted here: `gates.met` is used on `git commit`, and counting a PR comment would refuse the commit the comment is about. A plan that names only deliveries owes no gate, so the rule refuses with `no gate is owed here: the run's plan names only deliveries; gates.met is not met by an empty set; next: require step.met for the delivery step, name a gate in a plan step, or leave this repository out of the rule with repos` |
| `gate:<id>` | that gate is met |
| `invocation.prepared:<profile>` | the current run holds an invocation of that agent profile with no report yet, the state `resume` shows as `prepared` (built in v0.6.0-dev.39, [#250](https://github.com/writfold-dev/writfold/issues/250)). Judged from tracked text only; records that could not all be read never say "none" (`account::search`). The refusal ends `next: writfold kb agent prepare <profile> --input FILE --out DIR --for <gate>.<item>`. With `spawns` it makes a spawn of a reviewer wait until its invocation is prepared, so its report can be bound |
| `never` | never met (built in v0.6.0-dev.39, [#247](https://github.com/writfold-dev/writfold/issues/247)): a matched rule always takes its action. For an approval (`action = "ask"` on `writfold kb gate waive`), or with `agents` for "this call is not for these actors". Refused on a stop rule (`value.unmeetable`); `kb lint` warns `policy.always-deny` for `never` with `deny` and no `agents`, `repos` or `paths`. It is the constant fact `Unmet`, under `Calculus.no_never_passes` |
| `kb.published` | every KB record of this clone is on the upstream its branch tracks, as last fetched or pushed (built in v0.6.0-dev.38, [#243](https://github.com/writfold-dev/writfold/issues/243)): no uncommitted file under the KB root (modified, added, deleted or untracked) and no commit ahead of the upstream. A branch that tracks no upstream is unmet (`push it (git push -u)`); a detached `HEAD`, a branch with no commit, or Git that cannot be read is unknown (`cannot tell`), never met. Files Git ignores and stashes are left out. Local refs only: nothing is fetched. The refusal carries the counts: `KB has 2 commits not on origin/main and 3 uncommitted files (1 run directory never committed); commit and push them (git push)`. The fact is the proved `published_fact` (law U). Writfold never pushes for you, and commits only in [a KB that says so](kb-layout.md#a-kb-that-commits-what-it-writes) |
| `step.met` | the plan's current step owes nothing (met with no plan, or when every step is closed). Its deliveries are judged with its gates (built in v0.6.0-dev.1): `step deliver owes deliver:pr-comment [open]; next: writfold kb deliver prepare --mode pr-comment --from FILE` |
| `step.settled` | `step.met`, or the current step is a **spent loop** (built in v0.6.0-dev.15, [#79](https://github.com/writfold-dev/writfold/issues/79)): every round used without meeting its gates, so the session has nothing left there but to report. A Stop rule on it keeps a session going round a loop (its text names `writfold kb plan again`) and goes quiet when the loop is spent, where `step.met` would keep nudging. An unread plan is never settled |
| `checkpoint.fresh` | (built in v0.6.0-dev.81, [#474](https://github.com/writfold-dev/writfold/issues/474)) a checkpoint covers every write and shell call (a commit, a push and a post are shell calls) the session's ledger holds since the context was last cut, by any actor. A line whose every simple command is `writfold kb checkpoint` is a checkpoint; a command cut at 200 characters counts as an effect. Met when no write or shell line follows the last checkpoint line, or there is none. **Unknown** (a refusal, never a pass) when the ledger was not read whole, no session is known, or the harness does not report both file writes and shell commands. The refusal says how many calls are not covered and ends `next: writfold kb checkpoint`. Writing such a rule makes the hooks record the ledger, as `saw:` does. Judged by the proved `checkpoint_fresh` (`fresh_iff`, `fresh_unknown_unless_whole`). Under Claude Code it is usable in `stop` and `pre-tool-use` rules; a context cut is not a guard site there (the harness's pre-compact site is its own) |
| `sites.whole` | (built after v0.6.0-dev.80, [#745](https://github.com/writfold-dev/writfold/issues/745), [RFC](../rfcs/2026-12-19-sites-whole.md)) the session left its session-start mark and its [census](#the-census-of-sites) has no hole. **Unmet** with a hole or with no session-start mark; **unknown** (a refusal) when the marks file was not read whole (torn, cut, unreadable), when the session left none, or when an agent host's shell names no session. With no session and no agent host's shell marker the word is **met**, and `guard check` says on stderr that nothing was asked. A hole is not repaired within a session: a self-test that passes afterwards does not make it whole. The way on is a new session, with a checkpoint to carry the run. The refusal names the holes and ends `next: writfold kb guard selftest`. Accepted on `pre-tool-use` and `stop` rules and on `[[before]]` and `[[stop]]` rows, not in `close_requires` (a run is not a session). Judged by the proved `whole_fact`. Claude Code's binding names `CLAUDECODE` as its shell marker; a binding file gains an optional `shell_marker = "NAME"` |
| `run.closed-when-done` | (built after v0.6.0-dev.80, [#399](https://github.com/writfold-dev/writfold/issues/399), [RFC](../rfcs/2026-12-20-closed-when-done.md)) a **stop rule** only: unmet when the session's own current run has finished its plan (a plan, every step closed), a close would pass clean under `.writfold/runs.toml` (as `status --set closed` decides it, nothing written) and the run is still open. The refusal is `run <id> finished its plan and is still open; next: writfold kb status <id> --set closed`. Met with no current run, with a plan that still owes work, when the close would be refused, and once the run is closed. **Unknown** (a refusal) when the plan or the policy cannot be read, or the run has no plan and there is no run policy (every close is clean there and "finished" has no meaning). A run with a plan-less run policy reads as not finished. It reads no clock and no other session's run; `kb lint` refuses it on a `pre-tool-use` rule and `close_requires` does not take it. Judged by the proved `closed_when_done` |
| `delivery.ready`, `delivery.ready:<mode>` | (built in v0.6.0-dev.82, [#475](https://github.com/writfold-dev/writfold/issues/475)) every live delivery candidate of the current run (of that mode, when one is named) is ready as `deliver status` derives it: every check of its mode holds over its current bytes. A withdrawn candidate is not live; a run with none of the mode holds it. One candidate that is not ready refuses it (`next: writfold kb deliver check <id>`); one that could not be read or judged leaves it unknown, a refusal. Nothing is re-judged: the readiness is `deliver status`'s |
| `plan.fresh` | every done step still holds, including spliced steps but not earlier loop rounds ([#377](https://github.com/writfold-dev/writfold/issues/377), [RFC](../rfcs/2026-12-05-plan-fresh.md)). Checks each step's gates under their `accept` policies, its own run-record window, its bound deliveries and the [premises](run-graph.md#premises-the-records-a-step-relies-on) it recorded, including any adoption in force. Skipped, current and later steps are not counted. A run with no plan or nothing done meets it. Not a `close_requires` word |

What a session with no run, and a run with no plan, get from each requirement:

| Requirement | No current run | A run with no plan |
|---|---|---|
| `run.current` | unmet | met |
| `gates.met` | unknown (a refusal) | every gate defined for the repository is owed |
| `gate:<id>` | unknown (a refusal) | judged |
| `step.met` | unmet | met |
| `step.settled` | unmet | met |
| `plan.fresh` | unknown (a refusal) | met |
| `checkpoint.fresh` | met when the ledger holds no effect | met when the ledger holds no effect |
| `delivery.ready[:<mode>]` | unmet with no current run, else judged | judged |
| `kb.published` | judged (it is about the clone, not the run) | judged |
| `run.closed-when-done` | met | unknown with no run policy, else met (not finished) |
| `sites.whole` | judged (it is about the session, like `kb.published` about the clone) | judged |

To keep a blocking stop rule away from a session that did nothing, give it a [scope key](#a-stop-rule-scoped-by-what-the-turn-did), not a missing `run.current`: "no run is not a pass" stays true for every session the rule is about.

| `saw:shell:<words>` | the session's ledger holds, since the context was last cut and by this actor, a shell command those words name as a `commands` rule would (built in v0.6.0-dev.34, [#186](https://github.com/writfold-dev/writfold/issues/186); [below](#what-the-harness-reported-saw)). It says the command was run, not that it passed: a command that exited non-zero meets it too ([#1635](https://github.com/writfold-dev/writfold/issues/1635)); to require exit 0, use `saw:shell.ok:<words>` or a gate (`gate:<id>`) |
| `saw:shell.ok:<words>` | the session's ledger holds, since the context was last cut and by this actor, a shell command those words name that exited with status 0 ([#1635](https://github.com/writfold-dev/writfold/issues/1635); proved `guard::saw::shell_counts`). Refuses non-zero exits and older ledger lines that recorded no exit status |
| `saw:skill:<name>` | the ledger holds a load of that skill through the harness's skill tool, since the last cut and by this actor (v0.6.0-dev.34). For a skill a `.writfold/skills/<name>.toml` declares ([#712](https://github.com/writfold-dev/writfold/issues/712), [RFC](../rfcs/2026-12-19-skill-load-witness.md)) it is met only by a load line whose `digest` is that of the declared instruction bytes now, or by a whole read of the instruction file at that digest, by this actor since the last cut; a stale or name-only load is not a load |
| `saw:file.read:<glob>` | the ledger holds a read of a file whose path in its repository the glob matches, and the file's bytes are still the ones it had on disk when the read's line was written (v0.6.0-dev.36). A read of any range meets it: the line is about the file, not about how much of it the call returned ([below](#what-the-harness-reported-saw)) |
| `saw:file.read.whole:<glob>` | the ledger holds reads of a file the glob matches that, taken in the ledger's order, returned every line of it, from the line counts the harness reported with each read; the file still has the bytes their lines recorded (v0.6.0-dev.70, [#371](https://github.com/writfold-dev/writfold/issues/371); [below](#a-whole-read-sawfilereadwhole)) |
| `saw:spawn:<type>` | the ledger holds a spawn of an agent of that type (Claude Code's `Agent` tool, `subagent_type`) (v0.6.0-dev.36) |
| `saw:tool:<name>` | the ledger holds a call of that tool, of any kind (v0.6.0-dev.36) |

So "no plan" never means "no obligation" by itself: `step.met` is a statement about a plan step, and a run without a plan meets it, so a Stop rule built on it alone stays quiet when there is nothing to finish. When a missing plan, or a missing run, should not pass, put `run.current` or `gates.met` beside it in `require`.

**Guarding a scope change.** Add `plan.fresh` beside `gates.met` to [hold a push when only a step's premise moved](run-graph.md#a-scope-change-mid-run). It does not reopen the step. `owes:` names the first stale step in plan order and counts the others. A gate can have its own `next:`; for a moved, missing or ambiguous premise the line reads, for example:

```text
step change#1/design is done but no longer holds: premise TASK-1 [moved]; next: writfold kb plan status
```

An unread plan or adoption directory, an invalid event or a broken template snapshot is **unknown**, not an empty plan. For a partial judgment `owes:` names the first unread step and why, and counts the rest. A known stale step makes the requirement unmet even alongside an unread file on that same step. With only doubts it is unknown (`!unknown` in `guard status`). Either takes a matched rule's action; audit only logs. Upgrade before adding the word and remove it before downgrading: an older binary cannot apply a rule it cannot parse.

A refusal names the command it was for, the run it read with the pointer that chose it, and each unmet requirement. For a gate it can give the command that would meet it, taken from `gate status`'s `next:` lines:

```text
writfold guard rule commit-needs-gates (a guard, not enforcement): commit only when the run's gates are met; refused for `git commit -m`; run run-20261204T101500Z-ab12cd (this session's pointer); owes: gate unit [stale]; next: writfold kb gate run unit; gate review [open]; next: writfold kb gate attest review --statement TEXT --by WHO (rule: .writfold/guards/commit-needs-gates.toml)
```

#### A refusal accounts for its call

Since v0.6.0-dev.69 ([#392](https://github.com/writfold-dev/writfold/issues/392), [RFC](../rfcs/2026-12-04-refusal-accounts-for-its-call.md)). A hook answers for a whole call: when one command of `cargo fmt && git add -A && git commit -m x` is refused, so is the line. The refusal says so:

```text
writfold guard rule commit-needs-gates (a guard, not enforcement): …; refused for `git commit -m`; run run-20261204T101500Z-ab12cd (the clone's shared pointer: the run last made current here, perhaps by another session); owes: gate unit [stale]; next: writfold kb gate run unit; next: if this session works in another run: writfold kb resume RUN --here (writfold kb runs --open lists them) (rule: .writfold/guards/commit-needs-gates.toml)
writfold guard: the refusal is for the whole call. 2 other commands of it (`cargo fmt`, `git add -A`) were not refused on their own; a harness that honours this refusal ran none of them. Re-issue them on their own.
```

- **The command.** Each rule's reason names the command it matched, by its first three words (`refused for …`); a `tools` rule names the tool. Several rules refusing different commands each name their own.
- **The run.** `run <id> (<pointer>)`: the run the rule read for the directory the command acts in, and which pointer chose it: `this session's pointer`, `the work tree's pointer`, or `the clone's shared pointer`, which may have been set by another session. When the pointer is not the session's and another run is open, the reason adds `next: if this session works in another run: writfold kb resume RUN --here`. With no current run it reads `no current run`.
- **The second line.** Only when some command of the call would have passed on its own: how many, the first three by name (then `and N more`), and that they were refused with it. It states the decision, which Writfold made; that nothing ran is said of a harness that honours the refusal, which Writfold does not see. A call whose every command is refused gets no second line. Since v0.6.0-dev.71 (A8 of #392) the second line also names the commands nobody judged, `not judged: `bash -c echo` (runs its arguments).` for a program that runs its arguments, and `(more directories than one call judges)` for a command past the fourth directory of one call; it is printed for such a command whether or not another would have passed (law U at a call: `Calculus.call_whole_iff`; counted by the proved `writfold_core::account::remainder`). `guard check --json` gives each member `not_judged`, the reason or `null`.

Which command is named and what is counted are two proved kernels, `writfold_core::guard::call::witness` and `carried` ([laws](../writfold/laws.md): `Calculus.refused_has_witness`, `passing_never_witness`, `carried_disjoint`): a call that is not passed always has a command whose own decision it is, and a command that would pass alone is never named as the cause. Which simple commands a line has, the run's lookup and the words are tested. The delivery guard's denials carry the same run, pointer, command and second line ([delivery modes](delivery-modes.md#denials)); a [stop rule that blocks](#a-stop-rule-that-blocks) names the run and the pointer.

**Who may waive or attest.** `gates.met` accepts a waived gate and an attested one, whoever filed it. To keep waivers and attestations for people, make Claude Code ask before those commands run, in `.claude/settings.json`:

```json
{
  "permissions": {
    "ask": ["Bash(writfold kb gate waive:*)", "Bash(writfold kb gate attest:*)"]
  }
}
```

Like a guard, a permission rule reads the command line; it is not enforcement either.

### Past a guard

A refusal names what is owed. Each way past leaves a record. The ways, as `writfold kb guard status --ways` prints them (the table is data: [`guard check --json`](#any-harness-guard-check) gives each judged rule the rows for its requirements as `way_past`). A way for an `agent` meets the obligation; every way for a `person` sets one aside and leaves the record shown, and none of them makes a gate read `satisfied`:

| For | Actor | Kind | Command | Record |
|---|---|---|---|---|
| a gate that is open, stale, failed or unknown | agent | meet | `writfold kb gate run <id>` | `runs/<run>/gates/<id>-*.json` |
| a gate that is open, stale, failed or unknown | person | waive | `writfold kb gate waive <id> --reason TEXT --by WHO` | `runs/<run>/statements/<id>-*.json` |
| a gate that is open, stale, failed or unknown | person | attest | `writfold kb gate attest <id> --statement TEXT --by WHO` | `runs/<run>/statements/<id>-*.json` |
| a receipt, statement or cover row that is invalid | person | set-aside | `writfold kb gate set-aside FILE... --reason TEXT --by WHO` | `runs/<run>/statements/set-aside-*.json` |
| a session that is not whole | person | new-session | `writfold kb checkpoint --note TEXT, then start a new session` | `<git dir>/writfold/seen/<session>.seen` |
| no current run, or a closed one | agent | meet | `writfold kb checkpoint --new-run --project P --task T --note TEXT` | `runs/<run>/writfold-run.json` |
| a plan step that is not done | agent | meet | `writfold kb plan advance` | `runs/<run>/plan/done-*.json` |
| a plan step that is not done | person | skip | `writfold kb plan skip --reason TEXT --by WHO` | `runs/<run>/plan/skip-*.json` |
| a plan step locked by a policy that has moved | person | repin | `writfold kb plan repin --reason TEXT --by WHO` | `runs/<run>/policy/pin-*.json` |
| a done plan step that no longer holds | agent | meet | `writfold kb gate run <id>` | `runs/<run>/gates/<id>-*.json` |
| a done plan step that no longer holds | person | adopt | `writfold kb plan repin --step S --premise ID --revision R --reason TEXT --by WHO` | `runs/<run>/plan/adoptions/adopt-*.json` |
| a delivery check that is not met | person | waive | `writfold kb deliver waive --check NAME --reason TEXT --by WHO` | `runs/<run>/deliveries/<candidate>/statements/<check>-*.json` |
| a delivery candidate that is not meant | person | withdraw | `writfold kb deliver withdraw --reason TEXT --by WHO` | `runs/<run>/deliveries/<candidate>/statements/withdrawn-*.json` |
| a run's close_requires that is unmet | person | close-incomplete | `writfold kb status <run> --set closed --incomplete --note TEXT` | `runs/<run>/state/*.json` |
| a saw: requirement for a call another harness ran | person | record | `writfold kb guard record --session ID (the call's flags)` | `<git dir>/writfold/sessions/<session>.jsonl` |
| a rule that matches what it should not | person | edit | `edit .writfold/guards/<id>.toml` | `.writfold/guards/<id>.toml` |
| a gate whose definition asks too much | person | edit | `edit .writfold/gates/<id>.toml` | `.writfold/gates/<id>.toml` |
| a close_requires that asks too much | person | edit | `edit .writfold/runs.toml` | `.writfold/runs.toml` |
| a rule to be watched before it refuses | person | edit | `set mode = "audit" in the rule file` | `.writfold/guards/<id>.toml` |

What each refusal means, and what its way past shows once taken:

- A gate that is `open`, `stale`, `failed` or `unknown`: meet it, or `writfold kb gate waive <id> --reason TEXT --by WHO`: a tracked file in `runs/<run>/statements/`, bound to the gate's definition and the bytes in its scope, so it lapses when either changes; shown as `[waived]` by `gate status`, `resume` and the session-start context, as a `waived by … : reason` line by `gate lines` (so it reaches the commit message), and in `guard status` and the guard log
- A gate whose `accept` leaves out `waived` (`gate unit [waived, not accepted]`): meet it; there is no waiver route. Or change the definition in a reviewed commit: the change makes earlier evidence stale (built in v0.6.0-dev.3)
- An invalid receipt, statement or cover row (`invalid=N`): `writfold kb gate set-aside FILE… --reason TEXT --by WHO`: a tracked statement about the file's bytes, shown `!set-aside` with who and why; it lapses (`[spent]`) when the file changes or comes to read (from v0.6.0-dev.37)
- A done step whose premise moved: after review, a person can [adopt the revision for that step](run-graph.md#adopting-a-moved-premise-plan-repin---premise). A later step on the new revision does not change the original step. The adoption command is in the table, not in the refusal.
- No current run, or a closed one: start a run; there is nothing to waive
- An undefined gate, or no gate owed: define the gate, or narrow the rule with `repos`
- "cannot tell which repository": repeat the command with the directory written literally
- A rule that matches what it should not, or a KB that cannot be read: set `mode = "audit"` in the rule file: a one-line tracked change, visible in `git diff`, in `guard status` and in every trailer's `+dirty` count until it is committed or reverted, with the guard log recording what the rule would have refused meanwhile

There is no rule-level waiver. A refusal does not name a waive command, and an agent that is refused is not told how to excuse itself: the way past is in this guide. To keep `gate waive`, `gate attest` and both forms of `plan repin` for people, make Claude Code ask before they run, and before a rule file is edited, in `.claude/settings.json`:

```json
{
  "permissions": {
    "ask": [
      "Bash(writfold kb gate waive:*)",
      "Bash(writfold kb gate attest:*)",
      "Bash(writfold kb plan repin:*)",
      "Edit(**/.writfold/guards/**)"
    ]
  }
}
```

A permission rule, like a guard, reads what the harness shows it; it is not enforcement either.

Both can be printed from the table, so the guard and the permission rule say the same thing: [`recipes/claude-permissions.sh`](recipes/claude-permissions.sh) prints the `permissions.ask` block for every way whose actor is `person`, and [`recipes/person-verbs.sh`](recipes/person-verbs.sh) `[ask|deny]` prints a rule file for each (`require = ["never"]`, so a matched call always takes the action; a rule on `writfold kb status` matches every `status` write, because its first words do not read flags; `command_has` [below](#words-after-the-command-command_has-and-command_lacks) narrows a rule to some of them). Both are run by `apps/writfold/tests/kb_person_verbs_recipe.rs`.

A waiver is visible where a guard passes on it (built in v0.6.0-dev.1): `guard status` flags the rule `!waived` with a `waived:` line naming the gate, the reason, who and when, and the statement's file; the hook writes `writfold kb hook: guard rule <id> passed on a waiver: gate <gate>` to stderr and adds an entry to the [guard log](#the-guard-log).

### Trying a rule: audit mode

> Built in v0.6.0-dev.1.

A new or changed rule is where false refusals come from. With `mode = "audit"`, a `pre-tool-use` rule is matched and judged exactly as an enforcing one, but the harness is told nothing for it: stdout carries no decision from that rule, and one line goes to stderr, `writfold kb hook: guard rule <id> (audit) would deny: <reason>`. Its would-be decision goes to the guard log. An enforcing rule beside it still decides: a call an enforcing rule denies is denied, and both are logged.

- `guard status` keeps the rule's judged status (`would-deny`, `would-ask`, `would-pass`), flags it `!audit` with the line `mode: audit: a matched call is let through and logged`, and counts a refusing audit rule under `audit=` (shown only when not zero), not under `deny` or `ask`. A non-zero `audit` count exits 2: an audit rule that would refuse is not a clean answer.
- When the log shows the rule matching and never refusing, `guard log` says `next: remove mode = "audit" from <path> to enforce it`.
- **An audit states its end** ([#713](https://github.com/writfold-dev/writfold/issues/713), [RFC](../rfcs/2026-12-19-audit-ends.md)). `mode = "audit"` needs `audit_until = "YYYY-MM-DD"`, the last day it audits (the site's UTC day), and `audit_until` is refused without `mode = "audit"` (`rule.audit-unbounded`, `rule.audit-until-unused`; a day that is not a calendar day is `value.form`). Through that day nothing differs; the day after, the rule enforces and its refusal starts with `audit ended on <day>; this rule now enforces`. A site that cannot tell the day enforces. `kb lint` reads no clock and does not compare the day with today. `guard status` flags the rule `!audit until <day>`, and after the day `!lapsed <day>` until the keys are removed; `guard log` keeps its counts across the lapse; `kb policy` lists each audit rule's end (`audit_until`). The author names the day when writing the audit; Writfold never extends one: extending it is an edit to a tracked file.

#### A stop rule in audit

A `stop` rule takes `mode = "audit"` too, nudging or blocking (built in v0.6.0-dev.81, [#508](https://github.com/writfold-dev/writfold/issues/508)); before this a blocking stop rule could only be soaked as a nudge, which still continues the turn. It is judged as an enforcing one and the turn ends as if it were not there: stdout carries nothing for it, one line goes to stderr (`writfold kb hook: guard rule <id> (audit) would block: <reason>`, or `would nudge`), and one guard-log entry is written per evaluation, passes included, with `event: "stop"`, `decided` as `block`, `nudge` or `pass`, and `effect: "pass"`. It spends nothing: the turn's block count and the once-per-session nudge flag are left as they were, so an audit rule cannot use up an enforcing rule's `limit`, and the decision of a stop with an audit rule among its rules equals the decision without it. These are proved (`stop_audit_never_blocks`, `stop_audit_never_nudges`, `stop_audit_spends_nothing`, `stop_enforce_unchanged`, `stop_audit_changes_no_other_rule`; `proofs/Writfold/StopAudit.lean`).

- `guard status` shows `would-block` or `would-nudge` flagged `!audit` and counts it under `audit=` (exit 2). `guard log` has a row for it (`would-deny=` counts its blocks and `would-ask=` its nudges) and the same `next: remove mode = "audit"` line.
- `guard check --event stop` exits 0 for a stop where only audit rules are unmet, and says so on stderr.
- `kb lint` warns `policy.required-audit` for a required stop rule in audit.

### The guard log

> Built in v0.6.0-dev.1.

`<KB Git directory>/writfold/guard-log.jsonl` is what this machine's hook decided: one JSON line per entry, appended with one `write`, mode 0600, never committed. An entry is written for every evaluation of a matched audit rule (passes included, so a clean log can be told from a rule that never matched), every decision of an enforcing rule that is not a pass, and every pass that rested on a waiver; a call no rule matches writes nothing. The first time a rule matches in a session, one more line is written, `"kind":"matched"` with the rule, its digest, the session, the time and the decision, and no command text; at most one per rule, rule file version and session ([#719](https://github.com/writfold-dev/writfold/issues/719)).

```json
{"schema":"writfold-guard-log/1","at":"2026-11-16T10:02:11Z","via":"hook","session":"3f9c…","rule":"commit-needs-gates","rule_path":".writfold/guards/commit-needs-gates.toml","rule_digest":"sha256:…","mode":"audit","decided":"deny","effect":"pass","tool":"Bash","command":"git commit -m x","dir":"/home/u/src/api","repo":"api","run":"run-…","owes":["gate unit [stale]; next: writfold kb gate run unit"],"waived":[]}
```

`command` is the matched invocation as read ([above](#how-a-command-is-read)), cut to 200 characters; `rule_digest` is the SHA-256 of the rule file's bytes; `via` is `hook` or `edit-apply`. At 4 MiB the file is renamed to `guard-log.1.jsonl`, replacing the previous one. A log that cannot be written changes no decision; the hook says so on stderr. With no KB Git directory there is no log.

```sh
writfold kb guard log [--rule ID] [--since AGE] [--json]
```

One row per loaded rule, a `stop` rule included: for an audit rule `matched=`, `would-deny=`, `would-ask=` and `pass=`, for an enforcing one `deny=`, `ask=` and `passed-on-waiver=`, each since the first counted entry, with the five newest refusals (all of them with `--rule`) as `would-deny:`/`would-ask:` (or `deny:`/`ask:`) lines naming the time, the command, the repository, what was owed and the session. Counts are over the entries for the rule file's current bytes, so editing a rule restarts its count; older entries are reported as `earlier: N entries are for an earlier version of the rule file and are not counted`. Each row ends `sessions=M/N`: the sessions that matched the rule at its current bytes out of the sessions the log covers (any entry names one). A rule, audit or enforcing, with no match for its current version is flagged `!unmatched`. A stop rule "matches" in a session when a stop is judged against it (its `matched` entry says `block`, `nudge` or `pass`, never the turn's text); one that was never judged (a once-a-session nudge after the session's nudge, say, or a hook that never runs) is `!unmatched`. A stop rule's refusals are not counted in `deny=`/`ask=` (a stop is not a call): its row says `sessions=M/N` and, in audit, what it would have done. A rule in the log whose file is gone is listed as `removed`. The trailer counts `rules`, `entries`, `would-deny`, `would-ask`, `deny`, `ask` and `unparsed` (lines that did not parse, such as a torn last line, are counted and skipped). Exit 2 when an audit rule would have denied or asked, or any rule has not matched; otherwise 0. **Reading `!unmatched`:** a pattern that names nothing (a command spelled differently from the rule's `commands`, a path glob that matches no file), a site that does not run (the host does not call the hook for that tool, see `guard selftest` and the census), or a rule nobody needs (the work it guards does not happen here). The first two are repairs; the third is a deletion. A fresh log flags every rule: read it after real sessions. The note says it plainly: the log is this machine's only, never committed, and a guard, not enforcement.

### A hard stop at the end of a turn (recipe)

Writfold's [Stop nudge](#the-stop-nudge) only adds context. A stop that blocks the end of a turn until the run's gates are met is your own hook, and it must tell three exit codes of `writfold kb gate status` apart:

| Exit | Means | The hook |
|---|---|---|
| 0 | every gate the run owes is met | lets the turn end |
| 2 | a gate is owed (open, stale, failed, unknown, or an invalid definition) | blocks, naming the gates |
| 3 | no current run, or a refusal | lets the turn end; blocking here would wedge a session that has no run |

It must also let the turn end when the hook input has `stop_hook_active` set, or it blocks the continuation it caused and loops. `jq` reads the input and lists the owed gates from `gate status --json`:

```sh
#!/bin/sh
# Stop hook: do not end the turn while the current run owes a gate.
input=$(cat)
[ "$(printf '%s' "$input" | jq -r '.stop_hook_active')" = true ] && exit 0
cd "$(printf '%s' "$input" | jq -r '.cwd')" || exit 0
status=$(writfold kb gate status --json 2>/dev/null); code=$?
[ "$code" -eq 2 ] || exit 0   # 0: every gate met; 3: no current run or a refusal
owed=$(printf '%s' "$status" | jq -r '[.rows[] | select(.section == "gates")
  | select(.status | IN("satisfied", "attested", "waived") | not)
  | "\(.id) [\(.status)]"] | join(", ")')
jq -n --arg owed "$owed" '{decision: "block",
  reason: "The run owes gates: \($owed). writfold kb gate status names the next command for each."}'
```

Register it in `.claude/settings.json` (Stop takes no matcher):

```json
{
  "hooks": {
    "Stop": [
      { "hooks": [ { "type": "command", "command": ".claude/hooks/writfold-stop.sh", "timeout": 30 } ] }
    ]
  }
}
```

On a KB whose run owes `unit`, the hook prints `{"decision": "block", "reason": "The run owes gates: unit [open]. writfold kb gate status names the next command for each."}`; with `stop_hook_active` set, after `gate run unit` passes, and with no current run, it prints nothing and the turn ends. Claude Code also ends the turn after eight consecutive continuations, whatever the hook says. Like every hook, this one sees only one harness. The harness-neutral equivalent is CI running `writfold kb gate lines`, which exits 0 only when every gate is met.

### Holding a turn in a loop (recipe)

Built in v0.6.0-dev.15 ([#80](https://github.com/writfold-dev/writfold/issues/80)). For a session walking a [loop](run-graph.md#loops-a-step-that-repeats-until-its-gates-pass), two ways to keep it going round:

- **A guard rule** (a nudge, once per session or per turn with `repeat = "turn"`): `event = "stop"`, `require = ["step.settled"]`. While a round is left its text names `writfold kb plan again`; on a spent loop `step.settled` is met and the rule is quiet, where `step.met` would keep nudging.
- **A hard Stop hook** that blocks the end of the turn while the current loop step has a round left, and lets it end on a spent loop or a finished plan: [`recipes/loop-stop-hook.sh`](recipes/loop-stop-hook.sh). It only reads `writfold kb plan status`; Writfold decides nothing new there. Exercised by `apps/writfold/tests/kb_loop_recipes.rs`.

### A stop that requires a write (recipe)

> Built in v0.6.0-dev.1.

`writfold kb hook session-start` takes a mark named by the event's `session_id` when none exists, so a resume or a compaction keeps the first: `HEAD` and the blob ID of each dirty or untracked file, in `<KB Git directory>/writfold/marks/`, local and never committed. At the end of a turn, `writfold kb delta --since-mark "$session_id"` answers what was written to the KB since the session started, and exits 2 when nothing was. A Stop hook that blocks the end of a turn until something was written:

```sh
#!/bin/sh
# Stop hook: do not end the turn until this session wrote to the KB.
input=$(cat)
[ "$(printf '%s' "$input" | jq -r '.stop_hook_active')" = true ] && exit 0
session=$(printf '%s' "$input" | jq -r '.session_id')
cd "$(printf '%s' "$input" | jq -r '.cwd')" || exit 0
writfold kb delta --since-mark "$session" >/dev/null 2>&1; code=$?
[ "$code" -eq 2 ] || exit 0   # 0: something was written; 3: no mark or a refusal
jq -n '{decision: "block", reason: "Nothing was written to the KB this session: record what you found (writfold kb record, checkpoint or propose), or say why not."}'
```

As with the gate recipe above, it honours `stop_hook_active` and lets the turn end on exit 3, so a session without a mark is never wedged. Another harness calls `writfold kb delta --mark NAME` at its own start. The per-run form of the question is an ordinary gate (`findings-have-sources` from `writfold kb init --example learn`) or a `run-record` gate with `window.cited` ([gates](gates.md#run-record-checks)).

### Definitions with errors

A rule file that does not parse is skipped, never treated as a denial (a typo must not block all work), and the session is told. `session-start` adds one block to its context when a guard rule or gate definition that applies here does not parse: compact lines only, at most five, then a count, each ending with what it means. The block is absent when everything parses. `stop` adds the same block once per session, for guard rules; `pre-tool-use` writes the compact line to stderr and adds nothing to stdout.

```text
Definitions with errors (skipped until fixed; `writfold kb lint` shows each):
.writfold/guards/commit.toml:5:12: unknown requirement "gates.mett"; did you mean "gates.met"? This rule is not guarding.
.writfold/gates/lint.toml:4:9: unknown class "mechancal"; did you mean "mechanical"? This gate cannot be run or met.
```

`guard status` shows the rule as an `[invalid]` row named by its file and draws the fault on stderr:

```text
$ writfold kb guard status
error[value.unknown]: unknown requirement "gates.mett"
 --> .writfold/guards/commit.toml:5:12
  |
5 | require = ["gates.mett"]
  |            ^^^^^^^^^^^^ not a requirement
  |
  = help: did you mean "gates.met"?
  = note: a rule may require run.current, kb.published, sites.whole, run.closed-when-done, never, invocation.prepared:<profile>, delivery.ready, delivery.ready:<mode>, gates.met, step.met, step.settled, plan.fresh, gate:<id>, saw:file.read:<glob>, saw:file.read.whole:<glob>, saw:shell:<words>, saw:shell.ok:<words>, saw:skill:<name>, saw:spawn:<type> or saw:tool:<name>
```

The full reading is `writfold kb lint` ([errors](errors.md)).

### Inspecting rules without a hook

```sh
writfold kb guard status
writfold kb guard status --json
```

This read asks what each rule would decide **as if it had matched**, for the
current run and working directory. It takes no `--run`: it reads the same
[current run](#the-current-run-per-session-and-per-work-tree) the hook reads
for this session (`$WRITFOLD_SESSION`) and work tree, and a note says which
pointer decided; since v0.6.0-dev.71 (A6 of #392) that includes the clone's
shared pointer, the case where the run may be another session's, with
`writfold kb resume RUN --here` to attach this session to another run. PreToolUse rules
show `would-pass`, `would-deny` or `would-ask`; Stop rules show `would-nudge` or
`quiet`; a repository exclusion shows `not-here`. Each unmet requirement has an
`owes:` line with the existing next command. Unknown facts are flagged, and
unparsable files are separate `guard-rule … [invalid]` rows.

The trailer counts `rules`, `deny`, `ask`, `nudge` and `invalid`. Any non-zero
count in the last four gives exit 2; otherwise exit 0. No rule files gives
`answer=unknown reason=no-guards`, with the directory named, and exit 0.

No command, checker or hook is run and no nudge is recorded; ordinary Git/index
reads still occur. This is a guard, not enforcement. Stop status uses fresh
evaluation flags, not a particular session's already-nudged suppression. The
separate delivery guard is not evaluated, and an existing delivery configuration
is noted.

### Without a harness

These already take no harness: `writfold kb deliver match` (would the delivery guard pass this?), `kb handoff check`, `kb gate lines`, `kb guard status` (what each rule would decide for the current run) and the receiver's pre-receive hook ([receiver](receiver.md)). Since v0.6.0-dev.30 the guard rules do too, through `guard check` below.

### What the matcher decides

The plugin registers the PreToolUse hook for `Bash`, the edit tools and `mcp__*` tools. That matcher is the plugin's registration, not a limit of the binary: a rule that names any tool is judged for any event the harness sends, and a wider matcher in a team's own `.claude/settings.json` (for example `Read`, `Skill` or `Agent`) reaches those calls too. The cost is one `writfold` process per matched call.

### Any harness: `guard check`

The rules above are judged by the hook only for the events Claude Code sends
it. `writfold kb guard check` (since v0.6.0-dev.30) asks for the same decision
from any harness, wrapper or script:

```sh
writfold kb guard check --kind shell --command 'git commit -m x' [--tool NAME] [--cwd DIR] [--session ID] [--json]
writfold kb guard check --kind file.write --path src/a.rs --tool edit
writfold kb guard check --kind tool --tool mcp__slack__post
writfold kb guard check --from-event event.json --harness claude-code     # or - for stdin
```

It runs the delivery guard and then the rules exactly as `kb hook
pre-tool-use` does: the same matching, the same requirements, the same
reasons. It writes the guard log entry the hook would, with `via: check`,
and runs nothing. The exit code is the decision: 0 allow, 2 ask (a person
decides; a harness that cannot ask treats it as a denial), 3 deny, 1 usage.

**The index** (from v0.6.0-dev.90.3). Asked from flags, as a person, a Git
hook or a script asks, `guard check` is a command like any other: on a KB
without an index it builds one first, and waits up to 100 seconds for another
process that builds it. Asked with `--from-event` it is called from a
harness's hook, and like `kb hook pre-tool-use` it builds no index: see
[No index yet](#guard-rules). A wrapper that is called from a harness's hook
should pass the event with `--from-event`: only then is nothing built inside
the hook's time limit, where a build that ran past it would let the call
through.

```text
$ writfold kb guard check --kind shell --command 'git commit -m x'
guard commit [deny] git commit owes: no current KB run; start one: writfold kb checkpoint --new-run … @.writfold/guards/commit.toml
# note: a guard, not enforcement: it decides only the calls it is asked about
# decision=deny basis=judged posture=open rules=1 deny=1 ask=0 not-pass=1
```

An event has a **kind**: `shell`, `file.write`, `file.read`, `skill`, `spawn`
or `tool`. A `commands` rule applies to every `shell` event, whatever the
harness calls its shell tool; a `tools` rule compares the tool's own name;
`paths` reads the event's path. `--json` prints `"writfold_guard": 1` with
`decision`, `basis` (`no-rules`, `no-match`, `judged`), `posture`, `reasons`,
`owes`, one object per judged rule (`id`, `path`, `mode`, `command`,
`decided`, `effect`, `waived`, `owes`, and since v0.6.0-dev.69 `run` and
`pointer`: `session`, `tree`, `shared` or `null`) and the event as read
(`writfold-event/1`). Since v0.6.0-dev.69 it also prints, for the call,
`run` and `pointer` (the first judged rule's), `members` (one object per
simple command, or the one tool call: `command`, `decided`, `witness`) and
`carried`, how many members were refused only because they share the call
([a refusal accounts for its call](#a-refusal-accounts-for-its-call)). The
guard log line gains `pointer`.

**Bindings.** `--from-event` reads a harness's own event through its
binding. Claude Code's is built in (`--harness claude-code`, the default), and so is the Writfold harness's (`--harness native`, v0.6.0-dev.81, [#476](https://github.com/writfold-dev/writfold/issues/476)): it reports every kind and a read's line counts; its tools are `read`, `edit`, `run`, `kb`, `skill` and `spawn`, each with its subject at `tool_input.subject`.
Another harness gets a file, `.writfold/harness/<id>.toml`, checked by `kb
lint` like every definition:

```toml
schema = "writfold-harness/1"
id = "other"
session = "sessionId"          # where the event names its session
tool = "toolName"              # default tool_name
input = "args"                 # default tool_input
shell = ["bash: command", "terminal: commandLine"]   # tool name: input field
file_write = ["edit: path"]
file_read = ["view: path"]
skill = ["skill: name"]
spawn = ["task: agentType"]
reports = ["shell", "file.write"]   # the kinds this harness shows a hook
output = "result"              # default tool_response: where a call's result is
file_read_lines = ["view: range.first range.count file.lines"]   # first returned total
file_read_text = ["view: type text"]                             # optional: field & value for a text reply (#1591)
shell_marker = "EXAMPLE_HOST"   # optional: set in the shells the host spawns (#745)
```

`shell_marker` names the environment variable the host sets in the shells it spawns for its shell tool; `guard check` reads it to tell an agent's shell from a person's terminal for `sites.whole`, and `kb lint` checks it is a variable name.
A tool no list names is of kind `tool`. `actor`, `actor_type` and `cwd` name
further fields. `reports` is the binding's own statement of what the harness
shows; a kind it leaves out is one Writfold never sees there.
`file_read_lines` (v0.6.0-dev.70, [#371](https://github.com/writfold-dev/writfold/issues/371)) names, for a tool bound
under `file_read`, the three fields of the call's result (dotted paths under
`output`) that hold the first line returned, the number of lines returned
and the number of lines in the file; a binding without it reports no extent
(see [a whole read](#a-whole-read-sawfilereadwhole)). The built-in Claude
Code binding maps `Read` to `file.startLine`, `file.numLines` and
`file.totalLines` of `tool_response`.
`file_read_text` ([#1591](https://github.com/writfold-dev/writfold/issues/1591)) names, for a tool bound under `file_read`,
the result field and value that say the reply is text (`tool: field value`).
Both built-in bindings (`claude-code` on `Read` and `native` on `read`) map
`type text`: any other reply (an image, a PDF, a notebook, or a future kind)
is recorded as a plain `tool` call keeping its path, never as `file.read`. A
custom binding without `file_read_text` cannot tell text from a look, so it
records every reply of that tool as `file.read` (it can meet plain
`saw:file.read:`, never `saw:file.read.whole:`).

Nothing changes for an existing Claude Code setup: the hook's output is byte
for byte what it was. Without a harness that calls it, `guard check` guards
nothing; see the [limits](assurance.md#limits).

`writfold kb guard record` (v0.6.0-dev.34) takes the same event flags, or
`--from-event` with `--harness`, and appends the call to the session's
ledger after it ran, so a [`saw:`](#what-the-harness-reported-saw)
requirement can see it; `--event cut --session ID` records that the context
was cut. It writes nothing unless a rule that applies there requires `saw:`,
and judges nothing: exit 0 recorded or nothing to record, 1 on a usage
error or a line it could not write.

### From Git's own hooks

A rule on `git commit` or `git push` judges the command line a harness shows a hook, and a command can be spelled so that no harness sees those words (`sh -c 'verb=push; git $verb origin main'`, a script, an alias). Git's own hooks do not depend on the spelling: Git runs `pre-push` and `commit-msg` however the command was typed. The recipes [`git-pre-push.sh`](recipes/git-pre-push.sh) and [`git-commit-msg.sh`](recipes/git-commit-msg.sh) call `writfold kb guard check --kind shell --command 'git push <remote>'` (or `git commit`) and refuse on any answer but allow; a hook has no one to ask, so an `ask` refuses. No new verb or flag is involved. [`git-hooks-rehearsal.sh`](recipes/git-hooks-rehearsal.sh) shows the same refusal for a push written three ways (checked by `kb_git_hooks_recipe`).

What such a hook can read: the run, the gates, delivery and publication, the things the repository records. What it cannot: a `saw:` fact of an actor, because Git does not say which agent called it. With `WRITFOLD_SESSION` exported, the recipes pass it as `--session`, and a rule with `saw_by = "session"` is judged against that session's ledger. A hook can also be skipped with `git push --no-verify`, and a clone without the hook has none: it is a second place to guard, not enforcement (see the [limits](assurance.md#limits)).

### Proving the guards would run: `guard selftest`

A guard that did not run looks like a guard that passed. `writfold kb guard selftest [--hooks FILE] [--json]` proves, before a session, that this host's registrations would run:

```text
$ writfold kb guard selftest --hooks plugins/writfold/hooks/hooks.json
site session-start        ok       writfold 0.7.0-dev.13 posture=open rules=7 problems=0
site pre-tool-use         ok       writfold 0.7.0-dev.13 posture=open rules=7 problems=0
site stop                 MISSING  not registered in plugins/writfold/hooks/hooks.json
rule forge                UNSEEN   scopes tool mcp__forge__*; the PreToolUse matcher does not show mcp__forge__x
next: fix the registration or reinstall the plugin, then run writfold kb guard selftest again
```

It reads the registrations (`--hooks`, else `$CLAUDE_PLUGIN_ROOT/hooks/hooks.json`, else the plugin's file in the repository above the working directory), runs each command line as it is written with `sh -c`, with an event on stdin that carries `"writfold_probe": true`, and expects the answer within the registration's timeout (60 s when it has none). `kb hook <event>` answers a probe with one fixed line, `writfold-probe/1 site=… version=… posture=… rules=N problems=N`, and writes nothing: no ledger line, no mark, no guard log entry, no draft, no `CLAUDE_ENV_FILE` line. A command that does not resolve, exits without answering, prints something else or is too slow is `FAILS`; a site Core has and the file does not register is `MISSING`; a rule whose `tools`, `commands` or `kinds` the PreToolUse matcher would never show is `UNSEEN`; a rule that the site file requires and that did not load is `MISSING`. Exit 0 when whole, 2 on any finding (one line each, one `next:` line), 1 on usage.

**At session start** ([#746](https://github.com/writfold-dev/writfold/issues/746)). Where guard rules apply, the `SessionStart` hook runs the self-test once when the registrations file (`$CLAUDE_PLUGIN_ROOT/hooks/hooks.json`, else the plugin's file above the working directory) or the binary (version, size and modification time) differs from the stamp the last whole result left in `<KB Git directory>/writfold/selftest.stamp`. It writes the mark `site selftest whole` or `site selftest unwhole`; an unwhole result is one `systemMessage` line to the operator (not the model's context) with the findings and `next:`, under every posture, and the census reports it as a hole. It stays unwhole, and is asked again at each start, until a run is whole. When nothing changed nothing runs and nothing is printed. The probe runs each registered command once, inside the session-start budget (the hook's 30 s timeout).

Use it as the last step of installing on a host, and as a CI step after changing `hooks.json` or the rules. It cannot see a host that does not read the file it was given, a harness that does not run hooks, or a call the harness does not show a hook (see the [limits](assurance.md#limits)); it proves what the registrations would do, not that a host is reading them.

### Flows: rows that compile to rules

`.writfold/flows/<id>.toml` (`writfold-flow/1`, [#721](https://github.com/writfold-dev/writfold/issues/721), [RFC](../rfcs/2026-12-19-flows.md)) is a way of working in one file. A `[[before]]` row is a `pre-tool-use` rule (scope keys `kinds`, `tools`, `commands`, `command_has`, `command_lacks`, `paths`, `repos`, `spawns`; `require`; `action` `deny`, the default, or `ask`; `saw_since`, `saw_by`; `mode` with `audit_until`); a `[[stop]]` row is a blocking `stop` rule (`require`, `limit`, `repeat`, `agents`, `mode`, `audit_until`, and the same eight scope keys, [below](#a-stop-rule-scoped-by-what-the-turn-did); `kb flow show` prints it `at the end of a turn that wrote to src/**: …`). Each row may carry `say`, one sentence shown first in its refusal. Row `guideline` of flow `change` is the rule `change.guideline`, shown at the flow file in `guard status`, `guard log`, a refusal and `kb policy`, which counts flow files and moves its identity with them. A flow only adds requirements: `kb lint` refuses a row with no `require` (`flow.row-empty`), `agents` on a `[[before]]` row (`flow.row-agents`), `mode = "audit"` without `audit_until` (`flow.row-audit`), a row id used twice (`flow.row-twice`), an unknown key or table, and anything the same rule file would refuse (`flow.row-rule`). `required = ["flow:change"]` in `.writfold/guards.toml` makes a flow that does not load an undecided site, as a required rule does. A KB may hold flow files alone: `.writfold/guards/` need not exist, and a flow is read once whether the KB root is also the repository in view or not.

`writfold kb flow show [ID]` prints the text generated from the rows: per row, the effect it guards, what it owes (a skill with the file to read whole) and the row's `say`; the same files give the same bytes. The session-start packet carries it as a required part beside the plan position (when it does not fit whole, the last line says so and names `writfold kb flow show`), and so does a child's start (`SubagentStart`, cut at a line with a last line saying so). A project that repeats the sentences in its instructions file puts them between `<!-- writfold flow -->` and `<!-- /writfold flow -->`; `writfold kb flow show --check FILE` exits 2 when that block is not the generated bytes, and `kb lint` says the same as the warning `flow.text-differs` for `AGENTS.md` or `CLAUDE.md` of the KB or the repository in view. `kb lint` also warns `flow.restated` for a hand-written rule with the scope and requirements of a row. Each row is a rule node of the definition graph, so what it requires and spawns is named (a gate only a flow row requires is not `def.unreferenced`) and `kb policy --use` lists it as `<flow>.<row>`. Every scope key a row carries is in its line ([#814](https://github.com/writfold-dev/writfold/issues/814)): `repos` and `paths` as `in demo-*, not demo-scratch`, `command_has` as `with --force or -f`, `command_lacks` as `unless it has --draft`, a `saw:` row's `saw_since` and `saw_by` as `(seen by anyone in the session, ...)` when they are not the defaults, and a `[[stop]]` row's `agents` as `at the end of a turn of worker, not reviewer`. Every kind of call a row can scope is shown to Claude Code's hooks, so no row has a gap `flow show` would need to say; a row over mail or a withheld result is not writable.

### Paths

`paths` narrows a `tools` rule to the files it edits:

```toml
# .writfold/guards/source-edits-need-a-run.toml
schema = "writfold-guard-rule/1"
id = "source-edits-need-a-run"
event = "pre-tool-use"
tools = ["Edit", "Write", "MultiEdit", "NotebookEdit"]
paths = ["**", "!**/*.md"]
require = ["run.current"]
action = "deny"
description = "open a run before editing source"
```

- The file is the call's `tool_input.file_path` (`Edit`, `Write`, `MultiEdit`), else its `notebook_path` (`NotebookEdit`). A relative path is taken from the event's `cwd`, and `.` and `..` are resolved by name, since a `Write` may name a file that does not exist yet.
- It is matched relative to its own repository: the nearest directory at or above the file that holds `.git` (a directory, or a worktree's `.git` file), found by walking the filesystem. Nothing is spawned, and the index is not opened, so a path the rule leaves out costs what an unmatched rule costs.
- The globs are those of a gate's `scope`: anchored at the top of the repository, `*` and `?` within one segment, `**` across any number of segments. A path is matched when some pattern without `!` matches it and no `!` pattern does: **an exclusion wins wherever it appears**, so `["!**/*.md", "**"]` means the same as `["**", "!**/*.md"]`. At least one pattern must be an inclusion; a leading `/` or a `\` is refused.
- **A call with no file does not match** a rule with `paths`: a tool that names none (an MCP tool, `Bash`), or a file in no repository. Such a rule never refuses them; write a second rule without `paths` if they matter.
- `paths` is refused next to `commands`: a Bash command line names no single file.
- `repos` and `paths` look at different things: for a `tools` rule `repos` names the repository of the event's `cwd` (as `gate status` does), `paths` the edited file's own repository.

### How a command is read

> Built in v0.6.0-dev.1.

A `commands` rule reads the Bash command line the way the shell would split it, without running or expanding anything ([`writfold_core::command`](../../crates/writfold-core/src/command/mod.rs)). The delivery guard uses the same reader.

1. **Simple commands.** Words are split on blanks, with quotes and escapes removed; `;`, `&&`, `||`, `|`, `&`, a newline, `(` and `)` end a simple command; `#` starts a comment. Text inside quotes is one word and is never a command, so `echo "git commit"` and `ssh host 'git push'` do not match.
2. **Here-documents.** After `<<` or `<<-` and its delimiter word, quoted or not, the lines up to a line equal to the delimiter (leading tabs dropped for `<<-`) are data, not commands. Several on one line are read in order; `<<<` is an ordinary word; an unterminated here-document runs to the end.
3. **Leading words set aside.** `NAME=value` assignments; the shell words `if`, `then`, `else`, `elif`, `do`, `while`, `until`, `!`, `{` and `time`; the wrappers `command`, `exec`, `nohup`, `builtin`, `env` and `sudo` when the next word does not begin with `-`. A wrapper used with options (`sudo -u x git commit`) is left as it is and does not match.
4. **The command's name.** A first word holding `/` is compared by its last segment: `/usr/bin/git` is `git`.
5. **`git`'s global options.** Between `git` and its subcommand, `-C`, `-c`, `--git-dir`, `--work-tree`, `--namespace`, `--super-prefix` and `--attr-source` are dropped with their value (also as `--name=value`), and any other word beginning with `-` alone. `git -C ../api --no-pager commit` is compared as `git commit`.
6. **`--help`.** An invocation whose only word after the rule's words is `--help` does not match. `-h` and `--dry-run` do: their meaning differs from command to command.
7. **The directory.** It starts as the event's `cwd`. A simple command that is exactly `cd DIR`, not in a pipeline and not in the background, sets it for the commands after it in the same group; a `( … )` or `$( … )` group starts from the directory outside it, and its `cd` ends with it. `cd` alone is the home directory. `git -C DIR` (repeatable, each relative to the last) and `--work-tree DIR` apply to that invocation only. A relative directory is joined by name, `.` and `..` resolved by name.
8. **What is expanded.** A leading unquoted `~` or `~/`, and a word that begins `$HOME` or `${HOME}` followed by nothing or `/` and holds no other expansion, are the home directory (`HOME` in the hook's environment). `'~/b'` in quotes is a directory named `~`.
9. **What is never guessed.** A directory word holding any other expansion (`"$REPO"`), an unquoted `*`, `?` or `[`, `~name`, a home directory that is needed and not known; `cd -`, `pushd`, `popd` or `cd` with an option, and every later command of its group; `--git-dir` without `--work-tree`, or a `GIT_DIR` or `GIT_WORK_TREE` assignment.

10. **`writfold kb`.** The line is split by the parser that runs it, and compared with the verb and its positionals first and every other word after them: `writfold kb gate --json waive u` and `writfold kb gate --reason r waive u` are both `writfold kb gate waive u …`. When that cannot be told (the parser does not read the line, one of the two words after `kb` is an expansion, or `xargs` and its kind add words), a rule on `writfold kb` judges the line if it holds any word the rule names after `kb`, or an expansion that may be one. The `kb` tool's call is judged as the same command, by the same reading. A wrapper used with options (rule 3), an alias, a variable for the whole program and `cargo run` are not read.

**Where a rule is judged.** Each invocation a rule matches is judged at that invocation's directory: the repository is the one enclosing it, else the run's recorded worktree unless that is another checkout of the KB's own repository, else the KB's, as for the `cwd` before ([gates](gates.md); fixed in v0.6.0-dev.4). `cd ../api && git commit` and `git -C ../api commit` are judged against `api`, and `(cd ../api && make); git commit` against the repository the call started in. The KB root's rules apply to every invocation; a repository's own rules (the nearest `.writfold/guards/` at or above a directory) only to the invocations whose directory is at or below it. A `tools` rule is judged at the event's `cwd`. Several matched invocations with different directories are judged separately and combined (a denial wins), with the index opened once. At most four distinct directories are judged per call.

**A directory that cannot be told** is not a pass and not a guess. `run.current` is judged as usual; every requirement that needs a repository (`gates.met`, `gate:<id>`, `step.met`, `step.settled`, `plan.fresh`) cannot be evaluated, which takes the rule's action, with `cannot tell which repository this command acts on (git commit: a variable); name the directory literally`. A rule with `repos` applies, since the repository is not known. Only the KB root's rules apply to such an invocation. A fifth distinct directory in one call is treated the same way (`more directories than one call judges`). The way out costs one retry: repeat the command with the directory written literally.

**Read through** (unreleased, [#714](https://github.com/writfold-dev/writfold/issues/714)). The string given to `bash -c` (or `sh`, `zsh`, `dash`, `ksh`, with options before `-c`) and the words of `eval`, when they hold no expansion, are read as a command list; so is the text of a command substitution, `$(…)` or backquotes, inside one word (a commit message written with a here-document inside `"$(cat <<'EOF' … EOF)"` is read as `cat`). Their members are members of the call, judged like members written with `&&`, acting in the directory the shell was run from, to a depth of four. For `xargs`, `find -exec`, `watch`, `timeout` and `nice` the inner command's first words are read and the rest is marked not all read: a rule that names that command applies. The runner stays a command of the call as well (#818), with its words up to and including the flag that introduces what it runs: `bash -c 'cat a'` is `bash -c` and `cat a`, and `find . -exec ls {} ;` is `find . -exec` and `ls {}`, so a rule `commands = ["bash"]` with `command_has = ["-c"]`, or `commands = ["find"]` with `command_has = ["-exec"]`, judges them (`eval`, `xargs`, `timeout`, `nice` and `watch` have no such flag and are not kept). `read_invocations` says which members were read through (`partial`) and which hold a substitution it could not follow (`unread`).

**Not followed.** A string or script that holds an expansion (`bash -c "$CMD"`, `eval "$X"`), a substitution that does not end or that is deeper than four levels, an unquoted backquote spanning words; aliases, functions, scripts and Makefile targets; the remote command of `ssh`, which acts on another machine. A rule is a guard: each of these is a miss, never a refusal. The delivery guard can count them instead: under an `unclassified` policy each is opaque and gets the policy ([delivery modes](delivery-modes.md#everything-else-local-and-unclassified)).

### Words after the command: `command_has` and `command_lacks`

> Built in v0.6.0-dev.72 ([#397](https://github.com/writfold-dev/writfold/issues/397), [RFC](../rfcs/2026-12-04-rule-scope-words-and-patterns.md)).

A `commands` rule may list words the matched simple command must hold (`command_has`) or must not hold (`command_lacks`) for the rule to judge it. The words compared are those after the rule's first words, as the reader split them: quotes removed, so `-m "--force"` holds `--force`. A word is a listed word, or a listed word followed by `=` and a value (`--force=now` is `--force`). A redirection written apart from its target is compared joined: `2> /dev/null` is `2>/dev/null`.

```toml
# .writfold/guards/no-force-push.toml
schema = "writfold-guard-rule/1"
id = "no-force-push"
event = "pre-tool-use"
commands = ["git push"]
command_has = ["--force", "-f"]
require = ["never"]
action = "deny"
mode = "audit"
audit_until = "2027-01-31"
description = "a forced push is a person's call"
```

| The call | `command_has = ["--force", "-f"]` | `command_lacks = ["--dry-run"]` |
|---|---|---|
| `git push origin main` | not judged: told absent | judged |
| `git push --force origin main`, `git push origin main -f` | judged | judged |
| `git push --force=now` | judged | judged |
| `git push --force-with-lease` | not judged: another word | judged |
| `git push -fu origin main` | not judged: a cluster is another word; list it | judged |
| `git push --dry-run` | not judged | not judged: told present |
| `git push $FLAGS origin main` | judged: a doubt keeps the rule | judged: a doubt keeps the rule |
| `git push --dry-run $FLAGS` | judged: a doubt keeps the rule | not judged: `--dry-run` is plainly there |

**A word that is not read keeps the rule.** A word holding an expansion (`$FLAGS`, `"${X}y"`, a backquote) may be any word, so "it holds none of these" is never said of a command that has one: the rule is judged, and its refusal says why (``refused for `git push $FLAGS`; cannot tell whether git push holds --force or -f: "$FLAGS" is not read, and a doubt keeps the rule``). A listed `command_lacks` word that is plainly there leaves the rule out whatever else did not read. The decision is proved: `writfold_core::rulescope::in_word_scope` asks `guard::applies` with the two answers (`Calculus.hasWord`, `Calculus.word_doubt_keeps_rule`). A rule without the keys judges what it judged.

`command_has = ["2>/dev/null"]` on `commands = ["cat", "grep", "rg"]` judges `grep x f 2>/dev/null` and `grep x f 2> /dev/null`; with `require = ["never"]` it refuses them, and with `mode = "audit"` it soaks first while the [guard log](#the-guard-log) counts what it would have refused.

What the keys do not give: what a flag means (`-f` is forced for `git push` and "file" for `tar`; a rule names words under the commands it lists), a cluster (`-fu`), an abbreviation (`--forc`) or an alias, each of which is another word; and the inside of a program that runs its arguments, as above. A value that equals a listed word counts: for `command_has` that judges more, for `command_lacks` it leaves a rule out (`-m "--dry-run"` holds `--dry-run`), so prefer `command_has` for a rule that must not be escaped. The keys are refused without `commands` and with a blank in a word.

A rule never matches by working directory alone: a `pre-tool-use` rule names `commands` or `tools`, so `cat`, `grep` or a lookup verb inside a guarded repository passes unless a rule lists the tool `Bash` itself.

### How `repos` names a repository

A repository's name, for `repos`, is the first of:

1. its name in the KB clone's repository map (the map `kb stale` resolves `repo=` with; see [validation](validation.md));
2. the name of the [declared repository](assets.md) one of its remotes is at;
3. the last segment of its first remote's URL, without `.git` (`git@host:acme/ledger.git` is `ledger`; no remote is read by the name `origin`, since v0.6.0-dev.28, #198);
4. its main work tree's directory name, so a linked worktree answers to its clone's name (built in v0.6.0-dev.1).

A linked worktree is the same repository as its clone: a map entry for either names both (they share a Git directory), and so do its remotes and the clone's directory name. Before v0.6.0-dev.1 a linked worktree without an origin or a map entry of its own was named by its own directory; receipts filed from one under that name are now about another repository name and read `open` until the gate is run again. Nothing is relabelled.

A pattern with `/` is refused, so two clones with the same last segment (`acme/api` and `beta/api`) both answer to `api`. To tell them apart, map each clone under a unique name, or put the rule in that repository's own `.writfold/guards/` instead of the KB root.

**When a call passes.** No rule directory, an unparsable rule file (skipped, with a `writfold kb hook:` line on stderr; `writfold kb check` lists it as `check guards [attention]`), a call no rule matches, and a timeout all let the call through. A **matched** rule whose requirement cannot be evaluated (the KB, the index or Git cannot be read) is not a pass: it takes the rule's action, with "cannot read the KB" as the reason, as the delivery guard does. The way out of a wedge is the rule's own `ask`, or deleting the file.

**No index yet: one command passes** (from v0.6.0-dev.90.3, [#1226](https://github.com/writfold-dev/writfold/issues/1226)). The guard's hooks (`kb hook pre-tool-use`, the stop hooks and `guard check --from-event`) build no index. In a new work tree, or after an update that needs a new index, a matched rule therefore cannot read its facts and takes its action, with `cannot read the KB: there is no index yet. Run \`writfold kb brief\` by itself, then try again` as the reason. When another work tree of the repository has an index, the reason goes on: `that command takes over another work tree's index (738 MB) instead of building one, in about 8 s` ([#1357](https://github.com/writfold-dev/writfold/issues/1357); the time is an estimate from the size). Before it comes to that, a rule that requires only what a hook reads itself (`run.current`, `saw:…`, `checkpoint.fresh`, `sites.whole`, `invocation.prepared:…`, `kb.published`, `never`) is decided in a new work tree too: the hook reads the other work tree's index, compares every KB file of yours with it and derives the ones that differ in memory. It copies nothing and writes no row. It has one second; after a try that takes longer the next one waits five seconds, twice as long after each further one and a minute at most, and the reason ends with why. (`its index has to be built again` when there is one that this version cannot read or that a refresh cannot bring to the KB's state, `its index is being built by pid N (...)` while another process builds). A rule on every shell call would refuse the command that builds the index too, so that one command is not judged: a shell call whose whole command is `writfold kb brief`. It is compared as bytes after the spaces at both ends are taken off, and the shell is not parsed: `writfold kb brief --json`, `writfold kb brief && x`, `cd dir && writfold kb brief`, `/path/to/writfold kb brief`, a second line and a command substitution are all refused like any other call. The hook writes `writfold kb hook: the KB has no index a hook can read yet, so no rule was asked about \`writfold kb brief\`, which builds it or brings it up to date` to stderr. The exception ends with the build: once there is an index, the rule decides `writfold kb brief` as any other command, and a rule that read its facts and refused is not affected. An index whose tables are damaged, or that cannot be read for another reason (its directory, its permissions), is no exception either: that takes the rule's action for every call, and a person repairs it. If you run a deny rule on every command, this one command can run in a work tree without an index whatever the rule requires.

**A busy index** (from v0.6.0-dev.90.4, [#1270](https://github.com/writfold-dev/writfold/issues/1270)). One hook of the guard (`kb hook pre-tool-use`, the stop hooks, `guard check --from-event`) waits for the index within one time, all its waits together: for another process's write at every read, and for a process that builds. That time was two seconds up to v0.6.0-dev.91.1 and is the hook's 5 s for its work from v0.6.0-dev.91.1 ([#1272](https://github.com/writfold-dev/writfold/issues/1272)); between tries for a lock the hook waits as a command does. Past that a matched rule cannot read its facts and takes its action, with `cannot read the KB (its index is busy: another process is writing it. Try again)`; make the call again. Before, each read waited the ten seconds of a command, which is the timeout these hooks are registered with, and a hook that times out lets the call through: a call that a rule refuses could pass while another process held the index for about ten seconds. `writfold kb brief` is no exception here: there is an index, and building one would change nothing. `kb guard check` from flags is a command and waits as one. The hooks that only give context (session start, the prompt) wait half a second at a read, as before.

**The hook's deadline** (from v0.6.0-dev.91.1, [#1272](https://github.com/writfold-dev/writfold/issues/1272)). A harness ends a hook at its timeout (10 s as the plugin registers the guard's hooks) and then lets the call through, so a hook that is still at work then lets through what a rule refuses. The guard's hooks therefore end their own work before that, under every posture:

- **After 5 s the hook stops working on the index and waiting for Git** (five eighths of `WRITFOLD_HOOK_DEADLINE_MS`). A refresh that is not done by then stores nothing: the index is as it was, and no other process waits for it. A matched rule then cannot read its facts and takes its action. The reason says what was not read: `cannot read the KB: its index is 1500 files behind, more than a hook brings up to date in its time. Run \`writfold kb brief\` by itself, then try again` after a large pull or a branch switch, `cannot read the KB (git: ...)` when Git did not answer.
- **A rule decides from the KB as it was at a moment after the call began.** A command that finds another process writing the index, or the KB changed during three refreshes, answers from the index as it is and says `index=behind:<n>`. A rule cannot say that. On a KB that several agents edit, the index is rarely at the hook's own last look: another process is refreshing it, and when that one stores, the KB has moved on. So the hook goes on, round after round, for its 5 s, and takes the index in three cases:
  - it is at the hook's last look at the KB, as it is on a KB at rest, or after the hook's own refresh;
  - it is at an earlier look of the same hook;
  - its pin has changed twice in the same index file since the hook first read it. A refresh takes the write lock before it reads and stores only when the KB, observed again under that lock, is as it was observed before; the second of two writers took the lock after the first one stored, so the KB was at its pin after the hook began. One change is not enough, and a file that a rebuild put in place starts the count again.

  The facts of one decision of the rules are then read in one read transaction, in which the pin is read again; no other process stores meanwhile. What a rule reads from Git beside the index (whether work is published, which files are uncommitted) is a look of the same hook, and may be of another moment of the same call than the index is. The delivery guard reads its facts in a transaction of its own. An index that meets none of the three cases in the hook's time is no index to decide from: the rule counts as not decided and takes its action, with `its index is N files behind, and another process was writing the index for all of the hook's time` or `and the KB changed again during each refresh the hook had time for`. Before v0.6.0-dev.91.1 such a rule decided from the index as it was, however old, and did not say so. The model is [`spec/KbHookRead.tla`](../../spec/KbHookRead.tla).
- **A hook whose rules read only a run's own row does not wait for the index** (from v0.6.0-dev.91.1, [#1285](https://github.com/writfold-dev/writfold/issues/1285)). When every requirement of the rules that match a call is one of `run.current`, `saw:…`, `checkpoint.fresh`, `sites.whole`, `invocation.prepared:…`, `kb.published` or `never`, the hook does not bring the index up to date. It looks at the KB, reads the files that differ from the state the index was stored at, looks again, and when the two looks agree it derives those files in memory and reads the index with their rows in front of the stored ones: the stored rows of every path that did not change, and the rows of the changed paths as they are now. The run's record, which file wins a claimed ID, a project that only a directory names: each is worked out over both, as a rebuild works it out. It takes no write lock, waits for no other process and stores nothing.
  - What it reads this way is equal, table by table, to an index refreshed to the state the hook looked at (`files`, `claims`, `claim_aliases`, `sections`, `citations`, `records`, `aliases`, `dups`); a test checks that after random sequences of edits, and for each listed fact that it is what it is after a refresh. Every other table (references, edges, full text, stored verdicts) cannot be read this way: a query for one fails. So a requirement comes onto the list only with its own test.
  - The state the index was stored at is read again inside the read transaction the facts are read in, and a file the hook left alone because the index had its bytes is compared again there. When either differs, the hook starts again.
  - Any other requirement in a rule that matches (`gates.met`, `gate:<id>`, `step.met`, `step.settled`, `plan.fresh`, `run.closed-when-done`, `delivery.ready`), more than 64 MiB of changed files, six reads that each met an edit: the hook opens the index as the paragraphs here describe, for all the rules of the call, and on a busy KB it can then answer `cannot read the KB` in the words above and below.
  - A hook stores nothing, so until a `writfold kb` command runs, each call derives the changed files again. Measured on a generated KB of 2,515 files beside other work, where the hook takes 60 to 80 ms with the index at rest: with a new 650 KB file before each call, the 1st, 10th and 50th call took 95, 100 and 140 ms for prose and 77, 90 and 182 ms for files of 70,000 references each (31 MiB changed by the 50th); with a new small note before each call, 87, 85 and 103 ms. That is about 3 ms for each MiB changed since the last command, whatever is in the files, up to the bound. Any `writfold kb` command brings the hook back to its time at rest.
  - Memory: the hook holds the bytes of the changed files while it derives them, so its peak is those bytes plus about 11 MiB, 75 MiB at the bound of 64 MiB; a hook's peak with the index at rest is 46 MiB, so below some 35 MiB of changed files it takes no more than it did. At exactly 64 MiB the hook decided in 0.35 to 0.4 s beside other work. With one byte more it does as the paragraphs above say: prose was refreshed under the write lock and stored in 2.1 s with a peak of 133 MiB, and files of 70,000 references each got `its index is N files behind, with more references in the changed files than a hook derives` in 0.3 s.
  - `index::lens::admit` is the one place that chooses between the two, with a table for its test.
  - A hook that gets no view says why, when the index cannot be read either (from v0.6.0-dev.91.3, [#1441](https://github.com/writfold-dev/writfold/issues/1441)). The reason of the index comes first and the reason for no view after it, in brackets: `cannot read the KB: its index has to be built again. Run \`writfold kb brief\` by itself, then try again (the hook did not read the changed files itself: Git cannot compare the commit the index was stored at with this one)`. The other reasons are `they are more than 64 MiB`, `the KB or its index changed during each of the hook's reads`, and an error in its own words. Nothing is added when no view was asked for (a requirement outside the list, an index at the KB), or when the index's reason says the same itself: the hook's time was over, the index is busy, or both ways met the same error. An error on the way to a view that can pass by itself (the index busy, Git or the read of a file failing, an SQLite error that says nothing about the file) is tried again, as a read that met an edit is: six tries in all, within the hook's time. So is an index file that a build replaced between the hook's read of the pointer and its opening of the file: the hook reads the pointer again, as a command does, and looks at the KB again. An index that is damaged or not this build's is not tried again; the hook opens it as before, which deals with that.
- **A hook does not derive a change of more than 20,000 references.** What a file costs to derive is its references, written under the write lock; a file of 70,000 takes seconds beside other agents, and a hook that began one ran out of its time and had kept commands from the lock for nothing. The hook counts the references of the changed files before it takes the lock. Up to 20,000 it derives. Past that it writes nothing and says at once `its index is N files behind, with more references in the changed files than a hook derives`, unless the index is at one of the hook's own earlier looks. The next `writfold kb` command of any agent derives the change. The bound is on the files and not on the machine's speed: the same change gets the same answer.
- **When the index stayed behind, `writfold kb brief` passes,** as it does when there is no index: the same one command, compared the same way, and only for these reasons. It brings the index up to date, and the rule reads its facts again. It does not pass when Git did not answer or the index is damaged, nor when a read was kept out by another process's commit for all of the hook's time (a busy index): the brief would not help there.
- **At 8 s `kb hook pre-tool-use` answers with what it has,** whatever took the time. A rule that matched and has not decided takes its action, with `cannot read the KB (the hook's time was over before the KB was read). Try again`, and stderr says `the guard did not decide within 8000 ms`. A call that no rule matches passes under `open`; under `ask` or `deny` an event that is not decided by then gets the posture's decision, as before. What the hook was doing is abandoned with the process: a refresh that was being stored is undone by the next command that opens the index.
- **A call that no rule matches reads nothing** and passes at once, also after a large pull.
- The stop hooks stop their work at 5 s in the same way; they have no answer at 8 s of their own. A hook that the system ends, or that never starts, is outside what the binary can decide.

**Cost.** With no rule directory, nothing is opened: the hook reads one configuration file and two directory names and exits. Once any rule applies here, each call still reads the rule files, and a rule with `paths` walks up from the edited file looking for `.git`; only a matched call opens the index and judges the gates. The widened matcher means one hook process per `Edit`, `Write`, `MultiEdit` or `NotebookEdit` call. Measured on 13 November 2026 on a one-asset KB, the release binary, process start included, answered an `Edit` event in about 1.4 ms with no rule directory and about 1.5 ms with a rule directory whose rule did not match (300 calls each). A matched `git commit` with no current run, which opens the index, took about 9 ms; one that judges gates costs, on top of that, what `gate status` costs. Re-measured on 13 November 2026 for `paths` (release binary, 300 calls each): about 1.4 ms with no rule directory, 1.3 ms with a `commands` rule that did not match, and 1.4 ms for an `Edit` of a `.md` file that `paths = ["**", "!**/*.md"]` leaves out; an `.rs` edit that rule matches, with no current run, took about 10.5 ms. All are far inside the 10 s timeout. Re-measured on 15 November 2026 for the command reader (release binaries of v0.5.0-dev.9 and of this release, process start included, on a scratch copy of the fixture KB): an unmatched Bash event took 1.42 and 1.44 ms with no rule directory, and 1.43 to 1.48 and 1.45 to 1.52 ms with a rule directory (300 calls each, two rounds); a matched `git commit` judging one gate took about 13 ms with either (50 calls), and `cd DIR && git -C DIR commit` about 13 ms. A matched call costs that once per distinct directory, at most four. The guard log adds one append to a matched call that it records: re-measured on 16 November 2026 with this release, a matched `git commit` that an enforcing rule denies (and logs) took about 13.3 ms and the same call under `mode = "audit"` about 12.7 ms (50 calls each), against 13.6 to 14.0 ms in the earlier rounds, so the append is within the noise; an unmatched call writes nothing.

### What the harness reported: `saw:`

Built in v0.6.0-dev.34 ([#186](https://github.com/writfold-dev/writfold/issues/186), [RFC](../rfcs/2026-11-27-session-ledger.md)). A rule can require that something happened earlier in the session: "ask the KB before a broad search", "load the diagram skill before writing a diagram".

```toml
# .writfold/guards/lookup-before-search.toml
schema = "writfold-guard-rule/1"
id = "lookup-before-search"
event = "pre-tool-use"
commands = ["rg", "grep -r"]
require = ["saw:shell:writfold kb find"]
action = "deny"
description = "ask the KB before a broad search"
```

```text
writfold guard rule lookup-before-search (a guard, not enforcement): ask the KB before a broad search; owes: the harness has not reported a shell command `writfold kb find` by main since the context was last cut; next: run `writfold kb find` (rule: .writfold/guards/lookup-before-search.toml)
```

What it reads is the session's **ledger**, `<KB Git directory>/writfold/sessions/<session>.jsonl` (`writfold-session-event/1`): local, never committed, mode 0600, one line per call that ran, each written with one `O_APPEND` write. `kb hook post-tool-use` writes it for Claude Code (the plugin's `PostToolUse` hook now matches every tool); another harness calls [`writfold kb guard record`](#any-harness-guard-check) after each call. A line holds the kind, the tool, the subject (a command cut to 200 characters, a path or a name), the actor and its type, and who reported it; a read also holds the file's path in its repository, the SHA-256 of its bytes when the line was written and, when the harness reported them, its line counts (`"lines": {"first": 1, "returned": 411, "total": 411}`). A subject that was cut says so (`"subject_cut": true`), and the last command of a cut line is no witness of `saw:shell:`: it ran past the cut, so its last word may be a longer word cut short (`git push-mirror` cut after `push`) or a `--help` cut to `--hel` (fix in v0.6.0-dev.70, [#387](https://github.com/writfold-dev/writfold/issues/387); the law is `Calculus.lineWitness`, the kernel `extent::told`). A command that ends before the cut still meets, and a line of 200 characters or fewer is read as before. A ledger written by an earlier release has no `subject_cut` and reads as it did. Never tool output, file contents or prompt text. **Nothing is written unless a rule that applies here requires `saw:`**; without one the hook does what it did before.

- **Since the last cut.** A cut line is written at compaction (`PreCompact`, and session start with source `compact` or `clear`; `guard record --event cut` for another harness), on `/rewind` in the native harness ([#1193](https://github.com/writfold-dev/writfold/issues/1193)), and under Claude Code (v2.1.335+) when the `Interrupt` hook reports `reason: "rewind"` ([#1207](https://github.com/writfold-dev/writfold/issues/1207)). Any other `Interrupt` reason writes nothing, and hosts older than v2.1.335 behave as before. Because `Interrupt` names no prompt, the hook writes a `rewind` cut line with no mark, ending all credit since the last cut. Two limits remain under Claude Code: a rewind between turns is not covered (the hooks reference documents no event for it), and Claude Code ignores the `Interrupt` hook's output and exit code, so a ledger line that cannot be written cannot refuse the rewind. An event before a cut no longer counts: it is not in the model's context. Order is the order of lines, never the `at` stamp. `saw_since = "session"` reads the whole session instead.
- **By this actor.** A subagent's call (Claude Code's `agent_id`) is met only by that subagent's own events, since a worker has its own context; the main conversation is `main`. `saw_by = "session"` takes anyone's events in the session: a review rule met by a reviewer the main conversation spawned.
- **Only a text reply is a read; a look is not a read.** Under the built-in Claude Code and native harness bindings (and any custom binding with `file_read_text`), a read tool's completed call is recorded as `file.read` only when its reply says it is text (`type = "text"`). Any other reply (an image, a PDF, a notebook, or a non-text file) is recorded as a plain `tool` call keeping its path, and never meets `saw:file.read:` or `saw:file.read.whole:` ([#1591](https://github.com/writfold-dev/writfold/issues/1591)). When an unmet `saw:file.read:<glob>` matches a path that was only looked at, the refusal says `saw:file.read:<glob> is not met: <path> was looked at, and a look is not a read. Nothing the agent can do meets this for a picture: narrow the rule's glob, or set the rule to mode = "audit".`
- **A read is about the file's bytes, not about what the call returned.** The digest on a read's line is the SHA-256 of the whole file as it is on disk when the hook writes the line, which is after the call ran. It is not a digest of the text the tool returned, and the range a read was given (Claude Code's `offset` and `limit`) is not looked at: the binding takes the tool's `file_path` and nothing else. So a read of ten lines of a long file meets `saw:file.read:` exactly as a read of all of it does, and a file edited between the call and the hook is recorded at its bytes after the edit. A file that cannot be read when the line is written gets `"digest": null`, and such a line never meets the requirement. `saw:file.read:` is met only while the file still has the recorded bytes; after an edit the refusal says `the harness reported a read of docs/rust.md …, but the file has changed since; next: read …`. The glob is over the path in the file's repository; a file in no repository has no such path and meets no glob. The staleness case and the range case (a read given `offset` and `limit`, whose line carries the digest of the whole file) are run by `crates/writfold-kb/tests/ledger_kinds.rs` ([#372](https://github.com/writfold-dev/writfold/issues/372)). Whether a line is about the present bytes is the proved `extent::read_witness` (an empty or unreadable digest is never current). For a requirement on the whole file, see the next section.
- **Unknown, never a quiet no.** A ledger with a line that does not parse (a torn last line after a crash) or past 16 MiB is partial: a match still meets the requirement, but no match is `unknown`, so the rule takes its action and says `cannot tell whether the harness reported …: the session ledger is partial`. A kind the harness's [binding](#any-harness-guard-check) does not list in `reports` is `unknown` with `it does not report skill events`. No session ID is `unknown`. The decision is the proved `saw_fact` over `account::search` (a witness is enough; "it did not happen" needs the whole ledger), and [`spec/SessionLedger.tla`](../../spec/SessionLedger.tla) models the appends, the cut and a crash ([assurance](assurance.md#model-checked)).
- **What a skill load witnesses.** For a declared skill, a load is the host reporting a completed call of that name while the declaration held these bytes: the line's `digest` is that of the declared instruction bytes when the line was written (Claude Code's `PostToolUse` fires only for a call that succeeded, so a failed call leaves no line). It is not that the host put those bytes in the context: `kb lint` reports `skill.two-texts` (an error) when a host skill file `.claude/skills/<id>/SKILL.md` holds other bytes than the declaration, and `rule.skill-undeclared` (a warning) for a rule that requires a skill no file declares. Two loads are not reported calls and do not witness: a skill the operator types as a command (the host expands it into the prompt without a skill tool call) and a skill a host preloads into a subagent from its definition. Both are met by the whole read, which the refusal names first (`next: read docs/rust.md whole …`), so an actor with no skill tool can meet it too.
- **What it does not give.** A read the harness reported is all it is: not that the model read or understood anything. Claude Code fires the skill tool's hook only when the model calls the tool; a skill loaded another way is not in the ledger, and `saw:skill:` then refuses: load it through the tool. The file is in the clone and `guard record` can be run by anyone with a shell: `via` says who wrote each line, and a rule on `commands = ["writfold kb guard record"]` with `action = "ask"` is the companion, as for `gate waive`. `plan advance`, `gate status` and `handoff check` never read the ledger: what must outlive the session is an observation or a gate.

### A whole read: `saw:file.read.whole:`

Built in v0.6.0-dev.70 ([#371](https://github.com/writfold-dev/writfold/issues/371), [RFC](../rfcs/2026-12-04-read-extent.md)). `saw:file.read:` is met by a read of any range. When a rule needs the whole file, it requires the whole word:

```toml
# .writfold/guards/guidelines-first.toml
schema = "writfold-guard-rule/1"
id = "guidelines-first"
event = "pre-tool-use"
tools = ["Edit", "Write"]
paths = ["**/*.rs"]
require = ["saw:file.read.whole:docs/guidelines/rust.md"]
action = "deny"
```

It is decided from the **line counts the harness reports** with each read, never from the read's arguments: a read without `offset` and `limit` is not whole by itself, since Claude Code returns at most 2,000 lines of a longer file. Claude Code's `PostToolUse` input carries them in `tool_response.file` as `startLine`, `numLines` and `totalLines` for a text read (seen in session transcripts of Claude Code 2.1.332 and 2.1.336 on 4 December 2026, for reads with and without a range; the hook's own input was not captured separately); an image read's result has no line counts. The ledger line keeps the three numbers, never the text.

| The ledger holds, since the last cut and by this actor | `saw:file.read.whole:` |
|---|---|
| a read that returned lines 1 to 411 of 411, the file unchanged since | met |
| the same, the file changed since | unmet: `… but the file has changed since` |
| reads that, in the ledger's order, reach the last line (1 to 2000, then 2001 to 2411; or 1 to 2000, then 1500 to 2411) | met |
| reads that leave a line out (1 to 40 of 411; 1 to 2000 and 2100 to 2411) | unmet: `the harness reported reads of docs/guidelines/rust.md by main since the context was last cut that reach line 40 of 411, not the whole file; next: read docs/guidelines/rust.md through the harness's read tool from line 41` |
| the same reads out of order (2001 to 2411, then 1 to 2000) | unmet, `from line 2001`: a chain is read from the top |
| only reads without line counts (an image; a `guard record` line without `--lines`) | unmet: `the harness reported a read of … without saying how much it returned` |
| no read of the file | unmet: `the harness has not reported a whole read of …` |
| anything, over a partial ledger | a whole chain found: met; none: `unknown` |
| anything, from a harness whose binding maps no `file_read_lines` | `unknown`: `cannot tell whether the harness reported a whole read of …: it does not report how much of a file a read returned` |

Whether a chain is whole is the proved `extent::chain` (law `Calculus.reach`: a read extends the reach only when it starts at or before the line after it; every line the chain reaches was returned by some read, in any order). Reads of the file are chained only while their lines are about its present bytes (`extent::read_witness`); reads that disagree on the file's length are no account of it. `guard record --lines FIRST,RETURNED,TOTAL` (with `--kind file.read`) states the counts of a read a team's own hook vouches for.

**Under a harness that reports no extent** the word is never met, and the rule takes its action on every call it guards (with the example above, every `Edit` and `Write` of a `.rs` file), not on reads. It never degrades to the plain word and the rule is never skipped. It is said before it bites: `kb lint` warns `policy.unmeetable-here` and `guard status` flags the rule `unmeetable-here` when a binding in `.writfold/harness/` maps no `file_read_lines` (`under the binding other no read reports how much it returned, so this rule takes its action on every call it matches there; map file_read_lines in the binding, record reads with guard record --lines, or soak the rule with mode = "audit"`). It is a warning and not an error: a rule file with an error does not load.

**What it is about:** lines the harness reported returned, not characters within a line (a harness may cut a long line), and not that anything was read or understood. The digest is still the file's on disk when the hook wrote the line. A compaction starts the chain again. Run by `crates/writfold-kb/tests/ledger_whole.rs`.

Built in v0.6.0-dev.36 (the second slice): `saw:file.read:`, `saw:spawn:`, `saw:tool:`, `saw_since`, `saw_by` and `agents`. A spawn the harness reported is what a review rule can ask for:

```toml
# .writfold/guards/review-by-a-reviewer.toml
schema = "writfold-guard-rule/1"
id = "review-by-a-reviewer"
event = "pre-tool-use"
commands = ["writfold kb gate cover review"]
require = ["saw:spawn:reviewer"]
saw_by = "session"
action = "deny"
```

#### A read through the shell: `guard record`

`cat FILE`, `head FILE` or `sed -n 1,40p FILE` reaches the hook as a `shell` event: the built-in binding lists Claude Code's `Bash` tool under `shell` and only its `Read` tool under `file.read`. So a shell reader never meets `saw:file.read:`, and nothing passes quietly: the rule takes its action and says `the harness has not reported a read of docs/*.md …; next: read docs/*.md through the harness's read tool`.

Two things a rule file can ask for instead, and what each is:

| Rule asks | Met by | Binds |
|---|---|---|
| `saw:shell:cat docs/rust.md` | any reported command line one of whose simple commands starts with those words, written that way: `cat docs/rust.md`, `cat docs/rust.md \| head -1`, `cat docs/rust.md > /dev/null` | nothing: no digest is recorded for a shell event, so it stays met after the file is edited, and it says nothing about what reached the model |
| `saw:file.read:docs/*.md`, with a line written by `guard record` | a line your own hook or wrapper records after a shell read it vouches for | the file's bytes on disk when the line was written, as for a hook-reported read |

```sh
# after a shell call your hook decided was a read of this file
writfold kb guard record --kind file.read --path docs/rust.md --session "$SESSION" [--actor ID] [--cwd DIR]
```

It prints `recorded: file.read docs/rust.md` (or `nothing to record: no guard rule here requires saw:`) and appends one line with `"kind": "file.read"`, the absolute path, the path in its repository, the digest of the whole file at that moment and `"via": "record:flags"` (`record:<harness>` when `--harness` names a binding). `--session` is needed: a line belongs to one session's ledger. Without `--actor` the line is the main conversation's (`main`), so a rule judged for a subagent needs the subagent's ID there or `saw_by = "session"`.

- **What the line is.** The reporter's statement, named in `via`. Writfold saw no read: it was told one happened and looked at the file on disk. A reader of the ledger can tell a line Claude Code's hook wrote (`hook:claude-code`) from one recorded by flags, and a rule on `commands = ["writfold kb guard record"]` with `action = "ask"` keeps the verb for a person or a hook, as above.
- **Why Writfold does not map `cat` itself.** A command line does not say what was read or how much: `cat f | head -3` reads three lines, an alias, a function or a script may read something else or nothing, a redirect sends the text away from the model, and a harness cuts long output. Deciding what an arbitrary program does is a [stated limit](assurance.md#limits). Your hook knows which wrappers it trusts; it says so, under its own name.
- **Checked against.** The verb and its flags are tested for a `shell` event (`crates/writfold-kb/tests/ledger.rs`) and for the `file.read` form above (`crates/writfold-kb/tests/ledger_kinds.rs`, [#372](https://github.com/writfold-dev/writfold/issues/372)): a `cat` of the guide leaves the rule refusing with the message above, the recorded line reads `"via": "record:flags"` and actor `main` and meets `saw:file.read:docs/*.md`, and an edit of the file afterwards makes it stale. From a user report from a gated agent setup ([#370](https://github.com/writfold-dev/writfold/issues/370)).

**Actors on a rule.** `agents = ["*", "!reviewer"]` judges every call except a reviewer's. The type is the harness's `agent_type` (Claude Code sends it on a subagent's calls, and on every call of a session started with `--agent`); a call with neither `agent_type` nor `agent_id` is `main`. A subagent call whose type the harness did not tell keeps the rule: a rule is left out only on a told answer (the proved `applies`, `doubt_keeps_rule`). The guard log and `guard check --json` carry the actor and its type.

**Sessions on statements.** `gate attest`, `gate waive`, `deliver attest`, `deliver waive`, `gate cover` and `observe` run inside a session (the hook's `session_id`, else `$WRITFOLD_SESSION`) record `session` beside `by`, as given; `gate status` shows `(by agent in session …, …)`. Nothing judges it: like `--by` it is text, there so a reader can see that the author and the approver were one session. A record written outside a session keeps its bytes.

### The Stop nudge

A rule with `event = "stop"` without `action` nudges, and takes the scope keys of a `pre-tool-use` rule only to say [which turns it is about](#a-stop-rule-scoped-by-what-the-turn-did). At the end of a turn, after the Stop hook keeps its draft, the hook evaluates the stop rules and, when a requirement is not met, adds context for Claude once:

```toml
# .writfold/guards/finish-step.toml
schema = "writfold-guard-rule/1"
id = "finish-step"
event = "stop"
require = ["step.met"]
description = "finish the plan step (its reflection, if it is the reflect step) before ending"
```

It prints `hookSpecificOutput.additionalContext` for `Stop`, which Claude Code shows as hook feedback and which continues the turn so Claude can act on it ([checked against](#checked-against) the hook documentation: no Stop output adds context without continuing). So the nudge never fires while `stop_hook_active` is set, and how often it fires otherwise is the rule's `repeat`:

- `repeat = "session"` (the default): at most once per session. Once the session's local draft carries the `nudged` flag, the rule is not raised again.
- `repeat = "turn"` (built in v0.5.0-dev.3): at most once per user turn. Every Stop that is not itself a stop hook's continuation is the end of a turn the user started, so the rule is raised there while its requirement is unmet, whatever the flag says. **The loop bound:** the turn Claude continues because of the nudge ends in a Stop with `stop_hook_active` set, and the rule is silent there, so Writfold adds at most one continuation to a turn; the next user message starts the next turn. Claude Code's own cap of 8 consecutive continuations is never what stops it.

The text says which applies (`once this session` or `once a turn`). A session rule and a turn rule can sit side by side: after the first nudge only the turn rule is raised again. With no stop rule, the Stop hook opens nothing and spawns nothing, as before.

### A stop rule that blocks

Built in v0.6.0-dev.30 ([#184](https://github.com/writfold-dev/writfold/issues/184)). With `action = "block"` a stop rule does not nudge: while its requirement is unmet it prints `{"decision": "block", "reason": …}`, so Claude Code does not end the turn, at most `limit` times a turn (default 1, at most 8; `site::block_again`, proved bounded by `block_bounded`):

```toml
# .writfold/guards/finish-with-gates.toml
schema = "writfold-guard-rule/1"
id = "finish-with-gates"
event = "stop"
require = ["run.current", "gates.met"]
action = "block"
limit = 2
```

Since v0.6.0-dev.69 its reason names the run it read and the pointer that chose it, in the words of a [refusal](#a-refusal-accounts-for-its-call). The count is kept in the session's local draft and starts again at a Stop without `stop_hook_active` (a turn the user started). When the limit is spent the turn ends, and the next session's inbox says which rule was still unmet. A rule with [scope keys](#a-stop-rule-scoped-by-what-the-turn-did) does not then block the next turn for the same thing ([#932](https://github.com/writfold-dev/writfold/issues/932)): a stop that owes only what the actor's last turn ended owing, brought in by the same calls, is let through, the model is told `still owed from an earlier turn: …` once, and the inbox line stands. A new call the rule takes, or a rule without scope keys (which cannot tell one obligation from another), blocks as before. The hook marks no end of a turn, so a turn the operator interrupts changes nothing. `require = ["run.current", …]` makes a session with no run unmet, so "no run is not a pass" needs no new requirement. `guard status` shows such a rule as `would-block`. For another harness, `writfold kb guard check --event stop --session ID [--stop-active]` runs the same stop rules and exits 3 when one blocks.

### A stop rule scoped by what the turn did

Built for [#754](https://github.com/writfold-dev/writfold/issues/754) ([RFC](../rfcs/2026-12-19-stop-scope.md)). A `stop` rule and a flow `[[stop]]` row take the scope keys of a `pre-tool-use` rule: `kinds`, `tools`, `commands`, `command_has`, `command_lacks`, `paths`, `repos`, `spawns` (the same checks: `paths` needs `kinds` or `tools`, `command_has` needs `commands`). `agents` keeps its meaning: whose stop. With any of them the rule is judged at a stop only when the actor whose stop it is, or an actor it started, made a call those keys take at any time since the session began. A rule without them is what it was.

```toml
schema = "writfold-guard-rule/1"
id = "settle-what-you-edited"
event = "stop"
kinds = ["write"]
repos = ["*", "!notes"]
require = ["run.current", "step.settled"]
action = "block"
limit = 2
```

The scope is read once, at the call, by the reader a `pre-tool-use` rule uses. Where a scoped stop rule is in view the `pre-tool-use` site appends an `admit` line to the session's ledger before it answers, unless it denies: no command text and no path, only the actor, who started it, the call's ID, the rule directories in view, and per rule (by ID and scope digest) `takes`, `apart` or `doubt`. The `post-tool-use` site puts the same keys on its line, a shell call's written files get a `found: "tree"` line that answers the same way, and `guard check --session` and `guard record` write them for another harness. A call that was let through and then failed or was interrupted still brings the rule in. An `admit` line that cannot be written makes the call undecided (the posture decides; under `open` it passes and stderr says so). `ledger` lines are read by the kernel `writfold_core::guard::stopscope` (`stop_scope`, `in_stop_scope`; `Calculus.StopScope`).

A rule is left out only on a told absence: the ledger read whole, no call let through without a line (the session's marks hold none), and every line answering "not this rule". A torn ledger, a line that does not answer for the rule's present keys (written before they changed, or with no `stop_scope`), marks with no lines (so a call made where a repository's own scoped rule was not in view keeps that rule), an actor the host did not place, a shell call that may have written a file and has no end report, and a call with a member nobody read where the rule names commands each keep the rule. A rule left out is not judged, not logged as evaluated, and spends nothing of any `limit`.

| The session, since it began | Result |
|---|---|
| answered a question; made no call | quiet |
| read files and ran `git log` | quiet |
| edited a file (the rule says `kinds = ["write"]`) | judged |
| a child of the main agent edited a file | judged at the main agent's stop, and at the child's own |
| a sibling child edited a file | not judged at this child's stop |
| edited a file in an excluded repository only | quiet |
| a shell call wrote a file | judged (the tree's change is a write) |
| was let through to edit, and the edit failed | judged |
| torn ledger, or marks with no lines | judged: a doubt keeps the rule |

`guard status` shows the rule as `not-in-scope` with the reason, or with `brought in by: write (Edit) in api, by builder`, or `kept on a doubt: N lines do not answer for this rule`. A refusal at the stop names what brought the rule in after the rule's reason. `guard log` writes a `not-in-scope` entry once a session and says on the rule's row how many sessions left it out; a rule nothing ever brought in is still `!unmatched`. The first stop at which the rule is judged is its `matched` entry. A guard, not enforcement: it reads what the harness showed it.

## The current run: per session and per work tree

> **Status:** built in v0.6.0-dev.6. The decision (which pointer decides, which are written) is proved in Lean ([assurance](assurance.md)); reading and writing the pointer files is tested.

Several agent sessions can work on one KB clone at once, each on its own task, without sharing a current run. A KB clone keeps three kinds of local pointer under `<KB git dir>/writfold/`, and every hook and every verb without `--run` reads them in this order:

| Order | Pointer | File | Read when |
|---|---|---|---|
| 1 | the session's | `current-run.d/session-<session id>` | the session is known: a hook's `session_id`, or `$WRITFOLD_SESSION` for a verb |
| 2 | the work tree's | `current-run.d/tree-<16 hex>` (its second line names the tree) | the working directory is inside a Git work tree other than the KB's own. For a guarded command it is the work tree the command acts in (`git -C DIR commit` is judged for `DIR`'s) |
| 3 | the shared one | `current-run` | the run last made current on this clone. What a session starts from takes it into a repository only when its run is about that repository ([below](#the-shared-pointer-and-a-kb-with-several-projects)) |

**The most specific pointer that is set decides, whatever state its run is in.** A session whose run was closed is told `run <id> is closed`; it is not moved onto the open run a less specific pointer names, because that run may be another session's. A pointer naming a run the KB no longer has reads the same way. Start a new run, or attach to one, to move on.

**Making a run current writes every pointer the seat has**: `checkpoint --new-run` (and `checkpoint` on an existing run) writes the session's pointer when the session is known, the work tree's when the working directory is in one, and the shared pointer always. So a second session that starts a run moves the shared pointer and its own two, and never another session's pointer or another work tree's.

```text
session A in ~/src/api      checkpoint --new-run …   → session-A, tree(api), shared = run 1
session B in ~/src/billing  checkpoint --new-run …   → session-B, tree(billing), shared = run 2
session A: git commit       judged against run 1 (its session pointer; without it, tree(api))
a shell in ~/src/api        writfold kb gate status  → run 1 (the work tree's pointer)
a shell elsewhere           writfold kb gate status  → run 2 (only the shared pointer is left)
```

**How a session's ID reaches verbs.** Hooks receive `session_id` in their event. Verbs run by the agent's shell do not, so the `SessionStart` hook appends `export WRITFOLD_SESSION=<session_id>` to the file Claude Code names in `CLAUDE_ENV_FILE`; Claude Code runs that file before each Bash command of the session. The line is appended once per session ID and is the last one for the variable, so a resumed or forked session exports its own ID. With your own hooks instead of the plugin, do the same in your `SessionStart` hook, or `export WRITFOLD_SESSION=…` any other way; a value that is not a session ID (1 to 128 of letters, digits, `.`, `-`, `_`, no leading dot) is ignored. **Without it nothing breaks:** verbs fall back to the work tree's pointer, which already separates sessions working in different repositories or different worktrees of one repository. The session pointer adds the case of two sessions in one work tree, and a session that moves between repositories.

**A caller with neither** ([#1718](https://github.com/writfold-dev/writfold/issues/1718)). A script, a scheduled job or another harness that calls `writfold kb` without `WRITFOLD_SESSION`, outside a work tree of its own, reads the shared pointer: two such callers on one clone share a current run. A write that takes its run from the shared pointer says so on stderr (`no --run: run <id> was selected by the shared pointer, which any caller on this clone sets`); the answer and the exit code are unchanged. The collision is made visible, not prevented. To keep them apart, export `WRITFOLD_SESSION=<its own id>` for each caller, or pass `--run`.

**Attaching to a run.** `writfold kb resume <run> --here` makes an open run the current run of this session and work tree and then shows it; it writes the local pointers only, nothing tracked (a closed run is refused, exit 3). Use it for a reviewer session, a second agent or a new day's session that should work in an existing run. Tool calls made by a subagent fire the same hooks as the main conversation, so a subagent whose events carry the parent session's `session_id` reads the parent's run with no step; a separately started session attaches with `--here`, or passes `--run`.

### The shared pointer and a KB with several projects

One KB can serve several projects, and the shared pointer names whichever run was made current last. In a work tree of a repository other than the KB, session start, `kb brief`, `kb resume` and the harness follow it only when its run is about that repository ([#1582](https://github.com/writfold-dev/writfold/issues/1582)): the run names no project, or an asset of its project has the repository as its `locator`. Otherwise they take it that there is no current run, and say which run was not taken:

```text
run run-20261226T090000Z-ab12cd (alpha) was not taken: no asset of alpha names this repository; to take it on purpose: writfold kb resume run-20261226T090000Z-ab12cd --here
```

A pointer of the work tree or of the session was set there on purpose, and is followed whatever the project. A repository with no remote has no locator, so it takes only those. The KB's own work tree and a folder that is no repository read the shared pointer as before. The harness holds its choice of "the only open run" to the same rule.

`checkpoint` without `--run`, guard rules (`run.current`, gate and delivery guards), and `gate` verbs without `--run` follow a weaker rule ([#1612](https://github.com/writfold-dev/writfold/issues/1612)): they refuse the shared pointer only where the repository is **known** to be another project's.

| The repository (its remote against the `locator` of the KB's assets) | The run's project | Session start, `brief`, `resume` ([#1582](https://github.com/writfold-dev/writfold/issues/1582)) | Guards, `gate` verbs, `checkpoint` ([#1612](https://github.com/writfold-dev/writfold/issues/1612)) |
|---|---|---|---|
| no asset names it, or it has no remote | any | not followed (unless the run names no project) | followed |
| an asset names it | one of the asset's projects, or none recorded | followed | followed |
| an asset names it | another project | not followed; names the run and `writfold kb resume RUN --here` | not followed (no current run, nothing written); names the run and `writfold kb resume RUN --here` |

Pointers set on the work tree or on the session were set there on purpose and are followed under both rules. The KB's own work tree and a folder that is no repository are unchanged. Where a run was not taken, start a run for this project with `checkpoint --new-run`, pass `--run`, or take that run on purpose with `writfold kb resume RUN --here`.

**The KB's own work tree has no pointer of its own.** A run started with the working directory inside the KB is the shared pointer's (and the session's), so a verb run in the KB follows the run made current last.

**Cleaning up.** The pointers are local and untracked, one short file each. Deleting `current-run.d/` or any file in it only moves those seats to the next, less specific pointer. Nothing prunes them; a pointer to a closed run is harmless and says so when read.

**What is not separated.** A verb run with no session, outside every work tree (or inside the KB), reads the shared pointer, which is whichever run was made current last on the clone. In a shell that several sessions share, pass `--run` or export `WRITFOLD_SESSION`.

## Where the KB comes from

The hook uses `--kb DIR`, then `$WRITFOLD_KB`, then the project's `.writfold/kb.toml`, then the nearest KB above the working directory, where `--kb` is the plugin's optional `kb_root` setting and the working directory is the event's `cwd`. A hook or a guard does not go on to `~/kb` as a command does: it speaks without having been called, and its rules would refuse calls in folders whose owner never chose a KB. To have the rules of `~/kb` everywhere, set `WRITFOLD_KB` to it. Set `kb_root` when sessions start in code repositories and the KB is elsewhere.

## Under Claude Code: what Core can and cannot do

Core is whole without the harness: the same rule files apply under Claude Code's hooks, with what a foreign harness allows. Per site:

| | Writfold harness | Core under Claude Code hooks |
|---|---|---|
| Which calls are judged | Every call, by construction | The calls the harness shows a hook: the PreToolUse matcher above. A tool the matcher leaves out is not judged, and `kb check` names it ([below](#tools-no-guard-saw)) |
| Undecided | Denied | Passes unless the posture is `ask` or `deny`; a hook that is killed is seen only by the plugin's command, under the plugin's own posture ([a hook that died](#a-hook-that-died)) |
| Prerequisite | The host can do it and retry | Refuse and tell the model; the model must act |
| Shell | Contained, effects detected | The command line is read, not run: what a program does with its arguments is not seen |
| Result before record | Withheld until recorded | The model has the result either way |
| Prompt-time lookups | Injected at `prompt-submit` | Injected at `UserPromptSubmit` when the **prompt_lookup** option is set; the harness's own budget and recording as `by=host` are not available, so a `saw:` rule does not count that lookup |
| Subagents | Same engine, narrowed grants | What Claude Code reports as `spawn` (`Task`, `Agent`) |
| Mail between agents | A site | Not visible |
| Delivery bytes | The host posts the checked bytes | A route compares what it can read |
| Words on a refusal | `refused at <site>` | `a guard, not enforcement` |

### Files a shell call wrote

([#748](https://github.com/writfold-dev/writfold/issues/748), [RFC](../rfcs/2026-12-19-shell-written-files.md).) An edit tool's write is shown to a hook and judged before it happens. `sed -i`, a redirection, `cp` and a script that writes are shell calls: no hook sees the file. Where a write rule is loaded, the file such a call changes is found by comparing the tree and reported after the call. Nothing is refused or reverted, and nothing is added to the model's context.

A **write rule** here is a `pre-tool-use` rule with `kinds = ["write"]` and `paths`, and no `tools` (a rule that names a host's tool judges that tool). With one loaded:

- `pre-tool-use` lets a shell call through and takes the tree's state: for each repository the call acts in (at most 4), the `HEAD` commit and, for each path `git status` lists, its size, modification time and mode. No file is read. It is kept at `<KB Git directory>/writfold/trees/<session>/<call>.json`, mode 0600, keyed by the host's `tool_use_id`. Git is given 2 s.
- `post-tool-use` and `post-tool-use-failure` take it again within 2 s. A path listed after the call that was not listed before, or with another size, time or mode, changed. A path committed or restored during the call is clean. A file an edit tool wrote while the call ran is covered: it was judged at its own call.
- Each file a write rule takes is judged by that rule as an edit of the path by the same actor, with the facts as they are after the call. The proved kernels are `writfold_core::guard::after::{owed, found}`, and the report is the audit effect, which passes (`effect_audit_passes`).
- Where, in this order: a ledger line `kind: "file.write"`, `"found": "tree"` per file (at most 64 per call, then one line with `"more": N`), then one guard log entry `"event": "after"` per rule and call (`paths`, `first`, `decided`, `effect`, `owes`), then the state is removed. One stderr line per rule that would have refused: `guard rule R did not judge N files a shell call wrote (...); it would have denied: ... Nothing was refused or reverted.` A `found: tree` line meets no `saw:` requirement, and `checkpoint.fresh` counts it as the write it is.
- A call with no state before (the site did not run or missed its deadline), or none after, is reported `unknown`: log entries with `"paths": null`, no ledger line, one stderr line. It is never read as clean.

Where it is read: `guard log` adds `unjudged-write=N would-refuse=M` to each rule's row, flags it `!unjudged-write` and exits 2 when M is not zero; `guard status` flags the rule for the current session (count `unjudged-write`, exit 2); `writfold kb check` (area `hooks`) lists each retained session with reports, exits 2 on one a rule would have refused or an `unknown`, and on a state no report removed (one past 14 days is removed there).

Under the native harness the same report is made from what its `run` tool attributed to the command (no state is taken): the same ledger line and guard log entry, with `via` the harness; a command whose changes it could not attribute is `unknown`.

What it does not do: a write is still held only where a rule holds it later. A stop rule scoped by writes ([RFC](../rfcs/2026-12-19-stop-scope.md)) or the commit gate is what refuses it. A shell call that writes outside any Git repository, or a path `git status` does not list (ignored files), is not seen; the operating system's own protection is the way to stop that. A repository with more than 20 000 changed paths, or git not answering in 2 s, makes the report `unknown`. Cost: about 70 ms per state on a warm 100 000-file tree and 0.5 s after a fresh checkout ([measured](../rfcs/2026-12-19-shell-written-files.md#cost)); a KB with no write rule with `paths` pays nothing.

### Tools no guard saw

Under Claude Code the PreToolUse matcher names the tools a guard is shown. PostToolUse is registered for every tool. Where guard rules apply, both hooks append the tool's name (nothing else) to `<KB Git directory>/writfold/seen/<session>.seen`, and `writfold kb check` lists any tool that appears after a call but never before one, in an area `hooks`:

```text
check hooks [attention] tools no guard hook saw: WebFetch !attention
  next: add them to the PreToolUse matcher in plugins/writfold/hooks/hooks.json
```

It reports the current session only (`$WRITFOLD_SESSION`), and says nothing for a session with no marks.

### The census of sites

([#716](https://github.com/writfold-dev/writfold/issues/716), [RFC](../rfcs/2026-12-19-site-census.md).) Every hook event leaves one line in the same marks file, written with one `write` and only where guard rules apply: `site session-start`, `site pre-compact`, `site post-compact`, `site stop`, `pre <tool> <decision>` (`pass`, `ask` or `deny`, as judged) and `post <tool>`. The marks a session left imply others: any mark implies `site session-start`, a `post <tool>` implies a `pre <tool>` (a call ran unjudged), `site post-compact` implies `site pre-compact`. An implied mark nobody left is a **hole**, decided by the proved `writfold_core::census::holes`.

- `writfold kb check` (area `hooks`) lists each hole of every session retained on this clone (14 days), and exits 2.
- `guard status` and `guard log` add `!hole` with the current session's holes; `guard status` counts it (`hole=1`, exit 2).
- The session-start packet has one line when the previous session on this clone left a hole, and none otherwise.
- A session with passed `pre` marks, a stop and no `post` mark at all is a **doubt**, not a hole (every call may have failed), reported with exit 0.

A session in which no hook ran at all leaves nothing a clone can see; `writfold kb guard selftest` (RFC) is what covers it. A mark that cannot be written is lost silently, as before. Cost: one `write` of a few bytes per event, inside the budgets above; marks hold no command text.

### Failing closed under Claude Code

The plugin's **posture** option is the way to fail closed. With `ask` or `deny`, a call the guard cannot decide, every call when `writfold` is not on `PATH`, and a call whose hook ended without a decision ([a hook that died](#a-hook-that-died)) get that decision. The wedge it can cause: with `deny`, a rule file that does not parse (or a required rule that did not load) refuses every call that reaches the hook, the call that would repair the file included. The way out is outside the session: edit `.writfold/guards/` or `.writfold/guards.toml` in another terminal, or set the plugin option back to `open`. `ask` leaves the person to approve each call meanwhile.

#### A hook that died

From v0.6.0-dev.91.3 ([#1344](https://github.com/writfold-dev/writfold/issues/1344)). Claude Code lets a call through when a `PreToolUse` hook is killed, crashes, is missing or passes its timeout. Under `ask` or `deny` the plugin's command therefore runs `writfold` under `timeout -s KILL 9` and looks at how it ended. Exit 0 and 2 are a decision and are passed on unchanged. Anything else becomes:

| Posture | The hook ended without a decision, or `writfold` is not on `PATH` |
|---|---|
| `open` | as before: the call passes |
| `ask` | exit 0 with `permissionDecision: "ask"`; where Claude Code has nobody to ask, it does what it does with any `ask` |
| `deny`, or any other value of the option | exit 0 with `permissionDecision: "deny"`: the call is blocked |

The reason says what happened (the status, or no answer in 9 s; a missing binary and how to install it) and how to go on. When `writfold` itself is broken, open `/plugin`, choose Configure options and set **Guard posture** to `open`, repair it, and set the posture back. Should the command fail to print that answer, it ends with exit 2, which blocks too.

The three times are the hook's own deadline (8 s), the command's kill (9 s) and the timeout the plugin registers (10 s). A host without `timeout` runs `writfold` without it: a hang then ends at Claude Code's timeout and the call passes. It costs about 2.5 ms a call, and nothing under `open`.

**Not covered:**

- A posture set only in the KB's `.writfold/guards.toml`. The command reads the plugin's option, not the KB, so a hook that died passes unless the option is `ask` or `deny`.
- The shell of the hook itself being killed, never started, or stalled past Claude Code's 10 s.
- The other hooks. They add context or record what happened, and a dead one stops nobody. The `Stop` and `SubagentStop` hooks can hold a turn under a blocking rule, and one that dies lets the turn end: a session cannot repair a hook that will not run.
- A registration you wrote yourself, and hosts other than Claude Code.

Claude Code's own `"onFailure": "block"` is not used: it needs v2.1.295, cannot follow the posture, and its refusal does not say how to go on. `scripts/plugin_hooks_try.py` runs the plugin's command in real Claude Code binaries on this machine, with a stand-in for the API and a stand-in `writfold`; run it before a release that touches the plugin. Last run on 25 December 2026 with 2.1.358 and 2.1.294.

## Not built

- Writing `transcript_path` into the draft.
- A `fetch` option; the hook never touches the network.
- A built-in reflect nudge: the Stop hook says nothing about an open reflect step unless you add a `stop` [guard rule](#guard-rules) such as `finish-step` above. The inbox already derives it from the plan when the session ends, and a session that ends without `SessionEnd` is not listed.
- A warning without a decision (a `warn` mode): text added to a call that passes tests the wording of a message, not the rule. What matters before a rule blocks is every call it would have blocked, which `mode = "audit"` and the guard log record.
- Tracked receipts of guard decisions: the guard log is local to one machine on purpose (committed, it would conflict on every merge and publish command lines).

Evaluation of a session is a skill, [`writfold:evaluate`](skills.md#the-bundled-skill-writfoldevaluate), and a closing plan step, not a hook that runs a model. The inbox line above names it; the next session (or the user) invokes it.

## Checked against

**`CLAUDECODE` as a shell marker** (20 December 2026, https://code.claude.com/docs/en/env-vars, [#745](https://github.com/writfold-dev/writfold/issues/745)): the page says it is set to `1` in subprocesses Claude Code spawns: the Bash and PowerShell tools, tmux sessions, hook commands, status line commands and stdio MCP servers, and that IDE extensions also set it in their integrated terminals. A Git hook started from the Bash tool is a child of that shell and inherits it; that is Git's ordinary environment passing, and a manual run of a hook from the tool was not done. Two limits follow. A person's commit in an IDE extension's integrated terminal carries the marker and, with no session, reads as unknown, so a `sites.whole` rule on `git commit` refuses it: scope the rule with `repos` to the repositories only agents commit in, or have the person commit from a plain terminal. What the host's option that scrubs subprocess environments removes was not read (the page was read in part); where it removes `CLAUDECODE`, the shell reads as no agent and the word is met, the one permissive branch, so do not rely on the marker there either. `WRITFOLD_SESSION`, when the host exports it, is what names the session.

**`PostToolUseFailure`** (19 December 2026, https://code.claude.com/docs/en/hooks): the event name; it fires when a tool that started executing fails (a thrown error, an MCP error result, a Bash or PowerShell command that exits non-zero, with `Exit code N` as the first line of `error`); its input carries `tool_use_id`, `error`, optional `is_interrupt` and `duration_ms`; cancelling a running tool does not fire it; a call rejected before it ran, or by a permission denial, does not fire it either; it can only add context. `PostToolUse` fires after success only. The marks carry `tool_use_id` where the host gives one: `pre <tool> <decision> <call>`, `post <tool> <call>`, `fail <tool> <call>`; a `post` or `fail` mark with a call implies the `pre` of that call, and without one the reader counts by tool.

The event fields, output shapes, timeouts and exit-code rules above were checked on 12 November 2026 against the Claude Code documentation:

- https://code.claude.com/docs/en/hooks (SessionStart `source` and `additionalContext` with its 10,000-character cap; PreCompact, PostCompact, Stop and SessionEnd fields; the 1.5 s SessionEnd budget; PreToolUse `permissionDecision`; a timed-out PreToolUse hook does not block the call). Re-checked on 12 November 2026 for the session-start additions:
  - `source` is one of `startup`, `resume`, `clear`, `compact` ("after compaction") or `fork`. The page says SessionStart fires again "after `/clear` or a compaction", but it does not say whether earlier injected context survives a compaction.
  - `additionalContext` and plain stdout are each capped at 10,000 characters. Longer output is saved to a file, and only a 2,000-character preview stays in context.
  - PostCompact has no decision control and cannot add context, so SessionStart with `compact` is the place to re-inject.
  - The SessionEnd budget is 1.5 s. A per-hook `timeout` in a settings file raises it, up to 60 s, but "Timeouts set on plugin-provided hooks don't raise the budget". `CLAUDE_CODE_SESSIONEND_HOOKS_TIMEOUT_MS` overrides it. Both earlier readings were right, each for a different case, and the plugin's SessionEnd hook still spawns nothing.
- Re-checked on 13 November 2026 for guard rules and the Stop nudge, at https://code.claude.com/docs/en/hooks:
  - PreToolUse `permissionDecision` takes `allow`, `deny`, `ask` or `defer`, with `permissionDecisionReason`. The rules use `deny` and `ask` only; passing prints nothing, and "staying silent doesn't approve" the call.
  - Stop takes `decision: "block"` with a `reason`, or `hookSpecificOutput.additionalContext`, which is "non-error feedback": "The conversation continues so Claude can act on it", shown as `Stop hook feedback` rather than a hook error. Both pass through the same loop protections: the `stop_hook_active` input ("`true` when Claude Code is already continuing as a result of a stop hook") and a cap of 8 consecutive continuations. No Stop output adds context without continuing the turn, so the nudge uses `additionalContext`, once per session (or once per turn with `repeat = "turn"`), never while `stop_hook_active` is set.
  - Plain stdout from a Stop hook goes only to the debug log.
- Re-checked on 15 November 2026 for the hard-stop recipe, at https://code.claude.com/docs/en/hooks: Stop input carries `stop_hook_active` ("`true` when Claude Code is already continuing as a result of a stop hook"); `decision: "block"` "prevents Claude from stopping" and its `reason` is required and "tells Claude why it should continue"; a Stop hook has no matcher; and the 8-consecutive-continuation cap still applies (it resets each time Claude calls a tool). The recipe was run against a fixture KB with one mechanical gate in four states: owed (blocks), `stop_hook_active` set (passes), met after `gate run` (passes) and no current run (`gate status` exit 3; passes).
- Re-checked on 17 November 2026 for the session export, at https://code.claude.com/docs/en/hooks: "`CLAUDE_ENV_FILE` is available for SessionStart, Setup, CwdChanged, and FileChanged hooks"; "write `export` statements to `CLAUDE_ENV_FILE`. Use append (`>>`) to preserve variables set by other hooks"; "Each Bash command runs the file's contents as shell code before the command itself". The session ID reaches hooks only as the `session_id` input field; the page names no environment variable carrying it. "When a subagent calls a tool, tool events such as `PreToolUse` and `PostToolUse` fire the same configured hooks as in the main conversation, and the input carries the `agent_id` and `agent_type` common input fields"; the page does not say which `session_id` those events carry, so the guide does not either. Not run against a live Claude Code session: the hook was run with `CLAUDE_ENV_FILE` set by a test.
- https://code.claude.com/docs/en/plugins-reference (the plugin layout, `userConfig`, `CLAUDE_PLUGIN_OPTION_<KEY>`).

A manual run with Claude Code 2.1.322 confirmed the session-start context, the draft through `/compact`, and `--from-draft`. An interactive session and the marketplace install path were not covered by that run. They were on 21 November 2026 ([#29](https://github.com/writfold-dev/writfold/issues/29)), with Claude Code 2.1.328 and the v0.6.0-dev.11 binary: `claude plugin marketplace add writfold-dev/writfold` and `claude plugin install writfold@writfold` (both `--scope local`, in a clone of a real KB) installed the plugin from GitHub; in the interactive session that followed, a Bash call printed `WRITFOLD_SESSION=<the session's ID>`, so the SessionStart export through `CLAUDE_ENV_FILE` reaches later shell commands, and the session-start context held the `Writfold KB brief` block.
