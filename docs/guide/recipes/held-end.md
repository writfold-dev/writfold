# A stated end holds the turn

You can often say what done means as a command that exits 0: the checks of a
change pass, a tag exists, a file says what it should. An end typed into a
prompt is not a rule, and the turn may end before it is reached. A command
gate and a blocking stop rule make it one for the length of a turn
([#1590](https://github.com/writfold-dev/writfold/issues/1590)). What this
does not do is [below](#what-it-cannot-do); read that first if you want a
goal that lasts for hours.

For one session, `/goal until "CMD"`
([#1600](https://github.com/writfold-dev/writfold/issues/1600), from
v0.6.0-dev.91.7) is the short way: no file, and you say the end in the
session. The files below are for an end the project states for every session,
and for Claude Code.

## The two files

The gate runs your check. Put your command in `argv`, and in `scope` the
paths whose change should make an earlier pass stale:

```toml
# .writfold/gates/done.toml: the end, as a command. It exits 0 once reached.
schema = "writfold-gate/1"
id = "done"
version = 1
class = "mechanical"
argv = ["sh", "ci/done.sh"]
timeout_seconds = 600
scope = ["src/**", "ci/**", "release/**"]
outputs = []
description = "exits 0 when the stated end is reached"
```

The stop rule requires the gate:

```toml
# .writfold/guards/held-end.toml: no turn ends before the gate has passed.
schema = "writfold-guard-rule/1"
id = "held-end"
event = "stop"
require = ["gate:done"]
action = "block"
limit = 2
description = "the turn does not end before the stated end is reached"
```

- **For every session of the project**, commit both under the repository's
  `.writfold/`. The rule then holds every turn there until the gate has
  passed, a turn that only answers a question too. With `kinds = ["write"]`
  in the rule it holds only a session that has written something
  ([scope keys](../hooks.md#a-stop-rule-scoped-by-what-the-turn-did)).
- **For one session**, give it a linked work tree that no other session uses,
  and put the two files there without committing them. A rule in a repository
  applies only under that tree. Remove the files, or the tree, when the end is
  reached.

The session needs a current run (`writfold kb checkpoint --new-run`): the
gate's receipts belong to it. The gate declares `outputs = []`, so it runs
[in the sandbox](../harness.md), which reads the tree, writes nothing in it
and has no network. A machine without bubblewrap refuses it. A check that
must write names its places in `outputs`; one that needs the network says
`network = "allowed"`, and you are asked. The home folder is hidden in the
sandbox, so a tool that needs your sign-in finds none there.

## What happens

**The stop does not run the gate.** It reads what the run already holds, so
the model has to run `gate run`, and is told to. A model that answers early
reads this, and the turn goes on:

```text
writfold guard rule held-end (enforced at the harness site; the turn continues at most 2 times, then ends with this owed): the turn does not end before the stated end is reached; run RUN (this session's pointer); owes: gate done [open]; next: writfold kb gate run done --run RUN (rule: .writfold/guards/held-end.toml)
```

On the screen:

```text
✗ refused at stop by rule held-end
  owes  gate done [open]
  rule  .writfold/guards/held-end.toml
  next: writfold kb gate run done --run RUN
```

A gate that ran and failed reads `[failed]`, and one whose files changed after
it passed reads `[stale]`. When the gate has passed, the next stop passes and
the turn settles.

**The harness continues a refused turn twice.** The third refused stop ends
it, and its last line reads `ended with work owed`, never `done`. The rule's
`limit` does not raise this in Writfold's harness: it is read by Claude
Code's hook, where the same two files hold a turn up to 8 times.

## Waiting for a job outside

A check that waits, such as the checks of a pull request, is best run by the
model with a command that returns when the job does
([Waiting for an outside job](../harness.md#waiting-for-an-outside-job)), and
the gate run after it. For an end that lives outside the tree (a tag, a
service), the pass does not go stale by itself: make the gate `class =
"observed"` and give it `ages_as` ([gates](../gates.md)), or an old pass will
let a later turn end.

## What it cannot do

- **It holds inside one turn.** After the third refused stop the turn ends.
  Your next prompt starts a turn that is held again.
- **The turn's requests still run out.** A prompt has 300 model requests, its
  children's included, unless `[turn] requests` says otherwise
  ([what a turn may spend](../harness.md#spawning-by-profile)). A turn that has
  spent them ends with `ended: out of requests`, the gate passed or not.
- **Nothing wakes the session.** When the turn has ended no rule starts
  another one ([#989](https://github.com/writfold-dev/writfold/issues/989)).
- **It is not a goal.** Nobody approves it, nothing counts it over several
  turns, and an end you only type into a prompt is not a rule
  ([#460](https://github.com/writfold-dev/writfold/issues/460)).
- **The repository needs a home in the KB and a run.** Without a current run
  the requirement is unknown, which refuses, and `gate run` has nowhere to
  file a receipt.

`apps/writfold-agent/tests/scripted/held_end.rs` rehearses this with a
scripted model and these two files: two early answers are refused and the turn
settles when the gate passes; with a gate that never passes it ends with work
owed.
