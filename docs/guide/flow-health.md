# A flow's health as a gate

> **Status:** a recipe over features built in v0.6.0-dev.80 and earlier ([#716](https://github.com/writfold-dev/writfold/issues/716), [#717](https://github.com/writfold-dev/writfold/issues/717), [#719](https://github.com/writfold-dev/writfold/issues/719), [#713](https://github.com/writfold-dev/writfold/issues/713), [#727](https://github.com/writfold-dev/writfold/issues/727)), run by `recipes/flow-health-rehearsal.sh` ([#750](https://github.com/writfold-dev/writfold/issues/750)). Nothing here is new in Core: it is a mechanical gate, `gate:<id>` in a flow row, and the exit codes of commands that exist.

A flow is files: rules in `.writfold/guards/`, rows in `.writfold/flows/`, the site registrations (`hooks.json`) and the definitions they name. Any of them can be wrong in a way nothing shows until a call it was meant to refuse goes through: a rule that never matches, an audit whose day passed, a gate no rule asks for, a hook that is not registered. This page makes the flow's own health something a push is held for, and says what that does and does not show.

## The gate

One mechanical gate runs the four reads that already exist, in turn, and stops at the first finding with that command's own lines:

```toml
schema = "writfold-gate/1"
id = "flow-health"
version = 1
class = "mechanical"
timeout_seconds = 300
argv = ["sh", "flow-health.sh"]
scope = [".writfold/flows/**", ".writfold/guards/**", ".writfold/guards.toml", "hooks.json"]
description = "the flow's own files lint, check, self-test and log clean"
```

The script is [recipes/flow-health.sh](recipes/flow-health.sh). It runs `writfold kb lint --deny-warnings`, `writfold kb check`, `writfold kb guard selftest` and `writfold kb guard log`; a passing step prints `ok` and its command, and the first one that finds something prints `$ command`, that command's lines, and exits with its status, so the receipt is `failed` and its output tail is the finding. Two things are read from the output and not only the exit status: `kb check` reads the current run's gates, this one among them, and cannot be clean while it runs, so that one area is left to `gate status`; and `guard log` flags a lapsed audit without failing, which the script turns into a finding.

Its `scope` is the flow's files, so a receipt goes stale when any of them changes: the plugin's registrations (`hooks.json` here; give the path your host reads), the rules, the rows and the site file. A pass is a statement about those bytes.

## Owing it before a push

A flow row asks for the gate before a push, and a receipt that went stale is no longer a pass:

```toml
schema = "writfold-flow/1"
id = "release"

[[before]]
id = "health"
commands = ["git push"]
require = ["gate:flow-health"]
```

Add `repos = [...]` to the row to say which repositories hold the flow. A push where nothing in the scope changed since the last pass is not held; a push after any change is, until `writfold kb gate run flow-health` runs again:

```text
$ writfold kb guard check --kind shell --command git push --session s1
guard release.health [deny] git push owes: gate flow-health [open]; next: writfold kb gate run flow-health
$ writfold kb gate run flow-health
gate flow-health [satisfied] mechanical pass exit=0
$ writfold kb guard check --kind shell --command git push --session s1
guard release.health [pass] git push
```

The row names the gate, so `kb lint` counts the gate as wired (`def.unreferenced` reads the rows of a flow as it reads a rule).

```text
$ writfold kb gate status
gate flow-health [stale] mechanical pass exit=0
  why: changed in scope: .writfold/flows/release.toml
```

## What a finding asks for

The gate fails on the first finding. The rehearsal puts one of each kind in the flow.

**A rule or a definition that does not read** (`kb lint`, an error): fix it where the line says.

```text
$ writfold kb lint --deny-warnings
error[key.unknown]: unknown key `requires` in a guard rule
```

**A definition nothing names** (`kb lint`, a warning, which the gate treats as a finding): wire it where it is owed (a rule's `require`, a plan step, a delivery mode) or delete the file; `called_by = "person"` says that a person runs it.

```text
$ writfold kb lint --deny-warnings
warning[def.unreferenced]: gate orphan is named by nothing
```

**A hole in the registrations** (`kb guard selftest`): a site that is not registered or does not answer is the reason a rule would never have run. Fix the registration or reinstall the plugin; the self-test says which site and why.

```text
$ writfold kb guard selftest --hooks hooks.json
site stop                 ok       writfold 0.6.0-dev.91.7.4 posture=open rules=1 problems=0
site session-start        MISSING  not registered in hooks.json
```

**An `!unmatched` rule** (`kb guard log`): a rule the hooks have never matched. It is narrowed (it names a command nobody types), fixed (it names the wrong tool or path) or removed. The self-test above says whether the site it needs runs at all.

```text
$ writfold kb guard log
guard-log tag-needs-a-run [enforce] deny=0 ask=0 passed-on-waiver=0 sessions=0/1 since never @.writfold/guards/tag-needs-a-run.toml:1 !unmatched
```

**A lapsed audit** (`kb guard log`, `!lapsed`): an audit rule whose `audit_until` day has passed now enforces. Remove its two keys (`mode` and `audit_until`) to say it enforces, or move the day, in a reviewed change; do not leave it to lapse.

```text
$ writfold kb guard log
guard-log old-audit [enforce] deny=0 ask=0 passed-on-waiver=0 sessions=1/1 since never @.writfold/guards/old-audit.toml:1 !lapsed 2020-01-31
```

## What the gate does not show

- **Another host.** Each host runs the gate on its own clone and holds its own receipt, and `guard log` reads that host's log. The rules it reads are the same tracked bytes on both, so a finding of lint or of a rule's shape is the same everywhere; `!unmatched` and the self-test are about this host's calls and registrations only.
- **A session in which no hook ran.** The gate proves the registrations answer a probe and that the rules parse; it does not prove a given session called them. A session on a host where the plugin was not loaded is judged by nothing, and the gate cannot see it. `kb guard status` and the log of that session are where it shows.
- **A rule that matches and is wrong.** The log counts what matched; it does not know whether a rule says what you meant.

## Run it

```text
$ writfold kb gate run flow-health
gate flow-health [failed] mechanical fail exit=2
```

`recipes/flow-health-rehearsal.sh DIR` builds the KB above in a new directory and produces every output on this page; the docs gate runs it.
