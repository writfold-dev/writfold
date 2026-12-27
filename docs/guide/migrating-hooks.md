# Moving hand-written hooks onto Writfold

> **Status:** a recipe over features built in v0.6.0-dev.80 and earlier (the self-test is built in this change), run by `recipes/migrate-rehearsal.sh` ([#728](https://github.com/writfold-dev/writfold/issues/728)); the census step names [#716](https://github.com/writfold-dev/writfold/issues/716), which is not built yet, and says what to read until it is.

This page is for someone whose agents already run under a flow of hook scripts: a `PreToolUse` script that refuses a push, a `Stop` script that blocks a turn, a table in `CLAUDE.md` that says which skill to use. It says what each kind of hook becomes, what has no replacement and why, and the order to move in.

One lesson comes first. A flow that adopted Writfold's file formats and never ran the binary got none of what the formats are for: the formats were not the hard part. A rule file nobody's hook calls refuses nothing. Whatever you move, prove it runs (step 1 below), and keep the old hook until the rule is seen to run.

## What each kind of hook becomes

| A hook of yours that... | Is replaced by | Where |
|---|---|---|
| checks before an effect (refuses `git push` without a review, a write outside a directory, a tool call) | a guard rule on `pre-tool-use` with `commands`, `tools` or `paths` and a `require`; a requirement that belongs to a step of the plan is a flow row | [hooks: guard rules](hooks.md#guard-rules) |
| checks text about to be posted (a comment, a PR body, a message) | a delivery mode: a deny list, prose rules and gates over the candidate, checked before the post | [delivery modes](delivery-modes.md) |
| checks at the end of a turn (blocks the stop until a test ran or a note was written) | a stop rule: `event = "stop"` with `require`, a nudge or a block | [hooks: a stop rule](hooks.md#a-hard-stop-at-the-end-of-a-turn-recipe) |
| is run for a period to see what it would refuse | a rule with `mode = "audit"` and `audit_until`: judged as an enforcing rule would be, the call let through, the result logged | [adopting: audit first](adopting.md) |
| is a routing table in prose ("for a migration use this skill, for a review that one") | the generated flow text: the rows say which step owes what, and session start prints the position, so the table is no longer kept by hand | [run graph](run-graph.md) |
| is a Git hook that refuses a commit or push however it was typed | Git's own hook running a `guard check` (the one place a command typed inside `sh -c` is still seen) | [recipes/git-pre-push.sh](recipes/git-pre-push.sh) |

A rule is not a script: it names what is owed (`run.current`, a gate, a plan step, a published record) and the guard says whether it is met. Rewrite the condition as what must be true, not as the commands that check it.

## What has no replacement

- **A hook that only advises.** A script that prints a reminder and decides nothing has nothing to replace it: a rule that nobody holds to anything is the advice that is always there and never read. Keep it as a hook, or move the sentence to the instructions; do not make it a rule that always passes. (Session start follows the same law: a line it prints either describes where things are or asks for something a rule holds.)
- **A rule keyed on which workflow the model said it was following.** The guard judges the call and the state of the KB, never what the model claimed about itself. A check that begins "if the model says it is doing a release" has no stand-in. Key the rule on what a release does (a command, a path, a plan step) instead.
- **A check of the words of a task handed to a child.** A rule can scope a spawn by the agent that makes it and by what is owed, and it cannot read what the task says. If the words matter, make them a gate on the plan step that hands the task over.

## The order to move in

**1. Prove the registrations run.** Before moving anything, ask the host's own registration to answer a probe:

```text
$ writfold kb guard selftest --hooks hooks.json
site session-start        ok       writfold 0.6.0-dev.91.7.2 posture=open rules=1 problems=0
site user-prompt-submit   ok       writfold 0.6.0-dev.91.7.2 posture=open rules=1 problems=0
site pre-tool-use         ok       writfold 0.6.0-dev.91.7.2 posture=open rules=1 problems=0
site post-tool-use        ok       writfold 0.6.0-dev.91.7.2 posture=open rules=1 problems=0
site pre-compact          ok       writfold 0.6.0-dev.91.7.2 posture=open rules=1 problems=0
site post-compact         ok       writfold 0.6.0-dev.91.7.2 posture=open rules=1 problems=0
site stop                 ok       writfold 0.6.0-dev.91.7.2 posture=open rules=1 problems=0
site session-end          ok       writfold 0.6.0-dev.91.7.2 posture=open rules=1 problems=0
```

A line that is not `ok` (a site that is not registered, a command that does not answer, a rule whose tool the matcher does not show) is the reason a rule would never have run. Fix that first; see [proving the guards would run](hooks.md#proving-the-guards-would-run-guard-selftest).

**2. Move one rule, in audit.** Take the check that has refused most often. Write it as a rule, with `mode = "audit"` and an end:

```toml
schema = "writfold-guard-rule/1"
id = "push-needs-a-run"
event = "pre-tool-use"
commands = ["git push"]
require = ["run.current"]
action = "deny"
mode = "audit"
audit_until = "2099-01-31"
description = "a push only inside a run"
```

Leave the old hook in place. The rule is judged on every real call and refuses none. Ask the guard what it would say of a call:

```text
$ writfold kb guard check --kind shell --command 'git push origin main' --session s1
guard push-needs-a-run [deny (audit)] git push origin main owes: no current KB run; start one: writfold kb checkpoint --new-run --project P --task T --note TEXT @.writfold/guards/push-needs-a-run.toml
```

**3. Read what it would have done, for a week of real work.** The status shows the rule as it is judged now; the log shows each call it matched:

```text
$ writfold kb guard status
guard push-needs-a-run [would-deny] pre-tool-use git push requires run.current @.writfold/guards/push-needs-a-run.toml:1 !audit until 2099-01-31
  owes: no current KB run; start one: writfold kb checkpoint --new-run --project P --task T --note TEXT
  mode: audit: a matched call is let through and logged
$ writfold kb guard log --rule push-needs-a-run
guard-log push-needs-a-run [audit] matched=1 would-deny=1 would-ask=0 pass=0 !audit until 2099-01-31 !would-deny
  would-deny: git push origin main in kb; owes: no current KB run; start one: writfold kb checkpoint --new-run --project P --task T --note TEXT (session s1)
```

Compare each `would-deny` with what the old hook did on the same call: a call only one of them refused is the thing to settle before enforcing (the rule is too wide, or the old hook was). A rule in audit that never matched in a week of work is flagged `!unmatched`: it was wrong, or the call it guards does not happen. The census of what every rule and hook site saw ([#716](https://github.com/writfold-dev/writfold/issues/716)) is the check to use here once it is built; until then `!unmatched` and the log are what there is. Move on only when the log is clean for a week.

**4. Enforce, then retire the old hook.** Remove `mode` and `audit_until` from the rule (Writfold never promotes a rule itself), run the self-test again, and delete the old hook only after one real refusal by the rule. Then move the next check, one at a time, each through steps 2 to 4.

**5. Last, the prose.** A routing table goes when the rows that make it true are in the plan templates, not before: a table deleted early is advice that was being followed.
