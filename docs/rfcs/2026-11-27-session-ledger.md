---
rfc: "2026-11-27-session-ledger"
title: "A session ledger: what the harness reported, `saw:` requirements over it, and actors on rules"
status: accepted
implementation: partial
authors:
  - fable
created: 2026-11-27
updated: 2026-12-24
issue: https://github.com/writfold-dev/writfold/issues/186
milestone: "v0.6.0-dev.36"
supersedes: []
superseded_by: []
blocked_on:
  - "2026-11-27-guard-check-and-posture"
---

# RFC: A session ledger

Law S of [referents, remainders and sites](2026-11-27-referents-remainders-sites.md):
an event a site was sent may be remembered, and what is remembered is of
the *reported* class. Needs the event and the bindings of
[guard check and posture](2026-11-27-guard-check-and-posture.md).

## Proof obligations

**Kernel:** `writfold_core::guard::require` gains one fact function, and
`writfold_core::guard` one matcher.

```rust
/// How much of the session's ledger could be read for one kind of event.
pub enum Ledger {
    Whole,        // every line read
    Partial,      // some line did not parse, or the file passed its cap
    Unreadable,   // the ledger could not be read
    Unreported,   // the binding does not report this kind of event
    None,         // no session is known
}
/// `saw:<kind>:<pattern>`: `current` says a matching event is in the
/// ledger, since the last cut, by the judged actor, about the present
/// bytes. A match about other bytes is not current; the caller names it.
pub fn saw_fact(ledger: Ledger, current: bool) -> Fact;

/// Whether a rule judges an event, from what its scope says of the
/// event. A rule with no scope key is `applies(Met, Unmet)`.
pub fn applies(included: Fact, excluded: Fact) -> bool;
```

`saw_fact`: `Unreported`, `Unreadable` and `None` are `Unknown`. With
`current`, `Whole` and `Partial` are `Met`. Without it, `Whole` is `Unmet`
and `Partial` is `Unknown`. `applies` is false exactly when `included` is `Unmet` or `excluded` is `Met`: a rule is left out only on a told answer, and an actor the harness did not report keeps the rule (`Calculus.Site.applies`, `doubt_keeps_rule`; [the guard, second round](2026-11-29-guard-second-round.md)).

**Theorems** (`proofs/Writfold/Guard.lean`):

- `saw_fact_spec`: the table.
- `saw_met_iff`: `Met` exactly when `current` and the ledger is `Whole` or
  `Partial`. A witness is needed; nothing else meets it.
- `absence_needs_whole`: `Unmet` implies the ledger is `Whole`. A ledger
  that was cut short never says "it did not happen".
- `unreported_never_quiet`: an unreported kind is `Unknown`, so by the
  shipped `unknown_never_passes` a matched rule takes its action and says
  why.
- `stale_never_meets`: `current = false` is never `Met`. A file read before it was edited is not seen.
- `applies_spec`; `no_agents_unchanged` (a rule without the key applies as
  before) (stated as `applies(Met, Unmet) = true`).
- `saw_is_search`: for a ledger that is `Whole` or `Partial`,
  `saw_fact(l, c) = account::search(l is Whole, c)`.

**Mutants:** `partial-unmet`, `unreported-unmet`, `stale-meets`
(`saw_fact_spec`); `applies-ignores-exclusion` (`applies_spec`).

**Tested and unproved:**

- Appending: one line per event, one `write` with `O_APPEND`, mode 0600,
  as the guard log does. No tool output, file contents or prompt text is
  written.
- Reading: line by line; a line that does not parse makes the ledger
  `Partial`; a file over 16 MiB is read to the cap and is `Partial`.
- Finding a witness: kind, pattern (the shipped `scope` globs for paths,
  `command::matches` for command words, equality for names), actor, the
  last cut, and for a read the digest of the file's present bytes.
- The binding's `reports` list deciding `Unreported`.

A record is one append, and the order of the file is the order of events. Two hooks append to one local file and a cut line is written at compaction, so the append and the cut are modelled in `spec/SessionLedger.tla` before the ledger is wired (#229). A torn last line is a `Partial` ledger, which the kernel already decides.

## Problem

A team's flow says "the skill is loaded before work", "the knowledge base
is asked before a broad search", "guidelines are loaded before an edit".
None can be written:

- The requirement vocabulary is closed (`run.current`, `gates.met`,
  `gate:<id>`, `step.met`, `step.settled`; `guard/rules.rs:17-23`), and
  each asks about the run. None asks what happened in the session.
- An event is judged and forgotten. The guard log keeps only decisions
  that were not a pass, for audit.
- A rule has no actor. Claude Code reports `agent_id` and `agent_type` on a
  subagent's calls (`hooks.md:515`); nothing reads them, so a worker's
  calls and the main conversation's are one stream.

What is in reach today: `adopting.md` section 6 says to have the agent
record an observation, or cover a checklist item. Both are the agent's
own word. A hook that saw the read is a different issuer, and that is
the one thing this RFC adds.

What is not in reach, and stays so: that the model read or understood
the file. The requirement is named `saw`, and every refusal and guide
line says "the harness reported", never "the agent read".

## Decision

### The ledger

`<KB git dir>/writfold/sessions/<session>.jsonl`, schema
`writfold-session-event/1`, local, never committed, gone with the clone:

```json
{"schema":"writfold-session-event/1","at":"2026-11-27T10:02:11Z","session":"3f9c…","actor":"main","actor_type":"main","event":"post-tool","kind":"file.read","tool":"Read","subject":"docs/guidelines/rust.md","repo":"service","digest":"sha256:…","via":"hook:claude-code"}
```

- `subject` is a path relative to its repository, a skill name, an agent
  type, or the command's words cut to 200 characters. `digest` is the
  SHA-256 of a read file's bytes when the event was recorded.
- A **cut** line is written when the context is cut (Claude Code:
  `PreCompact`, and `SessionStart` with source `compact` or `clear`). An
  event before the last cut is no longer in the model's context.
- Written by `kb hook post-tool-use` (so a call that was refused or failed
  is not recorded) and by `writfold kb guard record`, which takes the
  flags of `guard check` and is what another harness calls.
- **Nothing is written unless a rule that applies here uses `saw:`.**
  With no such rule the hook reads two directory names and exits, as
  today. The plugin's `PostToolUse` matcher widens to every tool; the
  cost is one process start per call, about 1.5 ms as measured for
  `PreToolUse`.

### `saw:` requirements

```toml
# .writfold/guards/guidelines-before-edit.toml
schema = "writfold-guard-rule/1"
id = "guidelines-before-edit"
event = "pre-tool-use"
tools = ["Edit", "Write", "MultiEdit"]
paths = ["**/*.rs"]
require = ["saw:file.read:docs/guidelines/rust.md"]
action = "deny"
description = "open the Rust guidelines before editing Rust"
```

| Requirement | Met when the ledger holds, since the last cut, by this actor |
|---|---|
| `saw:file.read:<glob>` | a read of a file the glob matches, whose bytes are the file's present bytes |
| `saw:skill:<name>` | a load of that skill through the harness's skill tool |
| `saw:shell:<words>` | a shell command those words name, as a `commands` rule matches |
| `saw:spawn:<type>` | a spawn of that agent type |
| `saw:tool:<name>` | a call of that tool |

Two optional rule keys: `saw_since = "cut"` (the default) or `"session"`,
and `saw_by = "actor"` (the default: a worker's own events, since a worker
has its own context) or `"session"`.

"Lookup before search" is a rule on the search commands requiring
`saw:shell:writfold kb find`. Order needs nothing more: a requirement is
judged when the later call is requested, so "X before Y" is "X is in the
ledger when Y asks".

A refusal says what is owed and what it means:

```text
writfold guard rule guidelines-before-edit (a guard, not enforcement): open the Rust guidelines before editing Rust; owes: the harness has not reported a read of docs/guidelines/rust.md since the context was last cut (10:41Z); next: read it
```

Every `saw:` refusal ends with a `next:` that names the call that would satisfy it. Order is the line order of the ledger file, never the `at` stamp.

and, when it cannot know: `owes: cannot tell whether a skill was loaded:
the example binding does not report skill loads`.

### Actors on rules

`agents = ["*", "!reviewer"]`: patterns over the actor type, with `!`
exclusions, `main` for the main conversation. A rule without the key
applies to every actor. The guard log and `guard check --json` carry the
actor. Statements written inside a session (`gate attest`, `gate waive`,
`deliver attest`) record `session` beside `by`, as given, so a reader can
see that the author and the approver were one session. Nothing judges
it: a session id is text, like `--by`.

### What this does not give

- **Not understanding.** A read was reported; that is all.
- **Not every load.** Claude Code fires the skill tool's hook only when
  the model calls the tool. A skill loaded another way is not in the
  ledger, and `saw:skill:` then refuses a session that has it. The way
  out is to load it through the tool; the guide says so.
- **Not tamper-proof.** The file is in the clone, and
  `writfold kb guard record` can be run by an agent with a shell. `via`
  says who wrote each line, and a rule on
  `commands = ["writfold kb guard record"]` with `action = "ask"` is the
  documented companion, as it is for `gate waive`. This is the guarded
  tier.
- **Not evidence.** `plan advance`, `gate status` and `handoff check`
  never read the ledger. A run spans sessions and machines; a ledger does
  not. What must outlive the session is recorded with `observe` or a
  gate, in the agent's name, as today.

### What an existing setup can notice

- Nothing without a `saw:` requirement or an `agents` key.
- New: the requirement names, `saw_since`, `saw_by`, `agents`;
  `kb guard record`; `sessions/` under the KB's Git directory;
  `session` on statements written inside a session (a statement without
  it keeps its bytes).
- The plugin's `PostToolUse` matcher covers every tool.

## A rewind takes credit, never an obligation

Added 24 December 2026
([#1193](https://github.com/writfold-dev/writfold/issues/1193), for
v0.6.0-dev.93). The harness lets the operator go back to before an
earlier prompt. What leaves the conversation then is not credit for a
rule any more; what the session did is still done.

**The law.** After a rewind no requirement that was unmet is met. Whatever
is appended to a ledger, a line that was not credited is not credited
afterwards.

| After a rewind | |
|---|---|
| `saw_since = "cut"` (the default) | a line the rewound agent recorded from the turn it went back to no longer counts, whatever its kind |
| `saw_since = "session"` | counts: it did happen |
| what is owed (`checkpoint.fresh`, a stop rule's scope) | unchanged: the tree keeps a rewound write |
| `saw_by = "session"` | another agent's lines count as before, a child's from a rewound turn among them: it did see it, and that is what the rule asks |

**Two lines.** A turn that opens writes `{"event":"mark","actor":…,"number":n,"prompt":p}`:
`number` is never given twice in a ledger, and `prompt` is the prompt's
place in the conversation, which a rewind frees for the next one. A rewind
writes `{"event":"rewind","actor":…,"number":n}`, naming the first mark
still held for the prompt it goes back to, or `null` when none is held:
then everything the agent recorded before it is taken back. A message that
joins a running turn has no mark of its own, so a rewind to it takes
everything back. A rewind never takes a `cut` line, so going back to
before a cut brings nothing back.

**Order.** The rewind line is written before the model's adapter cuts the
conversation. If it cannot be written the rewind is refused with the
reason and a next step, and nothing of the conversation, the ledger or the
host's memory has changed. A process that dies between the line and the
cut leaves a ledger that says rewound beside a conversation that still
holds the turn: after a resume more is owed, never less. A resume redoes a
rewind only when the journal says it was done. A model that then cannot go
back also leaves the line, and the same holds. A line appended after one a
crash tore starts on its own line.

**The host's memory.** A rewind clears what the host loaded once for a
call, so an owed skill loads again, and forgets the reads an edit rests
on. A skill loaded in a turn that left is no longer put back after a cut.
The project's instruction files stay in front of the conversation, so
their reads are recorded again.

**Limit.** A rewind to before a context cut drops the rows the harness put
back after that cut with it; they come again at the next cut, and a rule
that requires a skill asks for it first.

**An older binary** reads neither line: it calls the ledger partial and
reads on, so a match it would have found it still finds and nothing else
is met. It does not know of the rewind, as today.

**Under Claude Code's hooks** the law covers compaction and clear only.
Its hooks reference, read on 24 December 2026, has no event for a rewind
made between turns. From v2.1.335 `Interrupt` is sent with `reason`
`rewind` when a rewind or an edited prompt ends a running turn; it names
no prompt, and Writfold does not register it. A session forked from
another has a ledger of its own.

**Proof.** `writfold_core::guard::rewind::held` and `named`, with
`never_returns`, `found_only_shrinks` and `unnamed_takes_all`
(`proofs/Calculus/Rewind.lean`), linked to the extracted kernel by
`Writfold.Core.Conform.rewind_held_implements` and `rewind_named_implements`.
`spec/SessionLedger.tla` gains the turns and the rewind, `CreditIsHeld` and
`NumbersUnique`, checked in `spec/SessionLedger.rewind.cfg`. The kernel's
mutants have not been calibrated yet.

## Compatibility and reversibility

An older binary refuses a rule with `saw:` or `agents` as it refuses any
unknown requirement or key: the rule is skipped and reported. Deleting
`sessions/` loses nothing tracked; every `saw:` requirement is then unmet
until the calls happen again.

Related work: #141 (retrieval observations) names the same stages, and its
"fetched by a later command" stage is a ledger line. The two share this
format; #141 adds what was selected and emitted.

## Alternatives

- **A gate class met by the ledger.** A gate's standing must be the same
  on every clone; a local ledger is not.
- **Publish events into the run.** A tracked line per tool call would
  conflict on every merge and publish command lines; the guard log stays
  local for the same reason.
- **Read the transcript.** It is one harness's file, written
  asynchronously, with prompts and outputs in it.
- **Do nothing; keep observations.** An observation is the agent's word
  that it looked. The team's incidents were sessions that did not know
  they owed anything.

## Evidence and tests

- Kernel tests; proofs gate; claims refresh.
- `crates/writfold-kb/tests/ledger.rs`: a read then an edit passes; an
  edit first is refused; the file edited after the read is refused
  (`stale_never_meets`); a cut between them is refused; a worker's edit
  after the main conversation's read is refused under `saw_by = "actor"`;
  a torn last line reads unknown, not unmet; a binding that does not
  report reads gives unknown with the reason; no `saw:` rule writes no
  file; two appends at once both land.
- Removing each kernel branch fails one of these.
- Guides: [hooks](../guide/hooks.md), [adopting](../guide/adopting.md)
  sections 5 and 7, [skills](../guide/skills.md), changes.md, design.

## Rollout

1. #229 (v0.6.0-dev.34): the kernels proved and linked; `spec/SessionLedger.tla`.
2. #186 (v0.6.0-dev.34), first slice: the ledger, `guard record`, `saw:shell` and `saw:skill`.
3. Same issue, second slice: `saw:file.read` with its digest, `saw:spawn`, `saw:tool`, `agents`, `session` on statements, cover rows and observations.

## Unresolved questions

1. **Owner:** this is the first record Writfold keeps of what a session
   did rather than of what a run holds, and the mission (12 November
   2026) says enforcement points are gates, not harness hooks. *Default:
   build it as guarded-tier, opt-in, local state; add a dated mission
   line with the first slice.*
2. **Owner:** `saw_since` defaults to the last cut, so a compaction makes
   a session read its guidelines again. *Default: yes; that is what
   "loaded" can honestly mean.*

## Decision log

- 2026-11-27: drafted from report 2's first ask, after checking that the
  binary judges any tool name it is sent and that no requirement can
  name an earlier event. Accepted under the owner's standing acceptance;
  not yet reviewed by the owner. Amends decision 1 of
  `2026-11-25-evidence-governed-execution` for the guarded tier.
- 2026-11-29: amended before the kernel is written, from the field feedback on v0.6.0-dev.31 (asked for a second time). (1) `applies` takes facts and is linked to `Calculus.Site.applies`. (2) `saw_fact` is linked to `Calculus.search` through `account.search`. (3) Requirement kinds are the event kinds: `saw:file.read`, `saw:shell`, `saw:skill`, `saw:spawn`, `saw:tool`. (4) Every refusal carries a `next:`; order is line order. (5) `saw:shell` and `saw:skill` ship in the first slice. The kernels land in #229 (v0.6.0-dev.33) and a TLA+ module models the append and the cut.
- 2026-11-29: kernels written (#229, v0.6.0-dev.34). `saw_fact` takes no `stale` argument: no answer depended on it, so a stale match is passed as `current = false` and the caller names it in the refusal. The mutant `stale-meets` is a witness-free `Met` over a whole ledger. `spec/SessionLedger.tla` holds its invariants; two mutants fail theirs.
- 2026-11-29: first slice wired (#186, v0.6.0-dev.34): the ledger, `kb guard record`, `saw:shell` and `saw:skill`, with the defaults `saw_since = "cut"` and `saw_by = "actor"` and no rule key for either yet; the keys, `saw:file.read`, `saw:spawn`, `saw:tool`, `agents` and `session` on statements stay for the second slice. An absent ledger file reads as a whole, empty ledger: nothing was reported in the session. The kind a call came through is unreported when the reporting binding's `reports` leaves it out; a call described by `guard check` flags vouches for every kind. The mission line of unresolved question 1 is left to the owner.
- 2026-11-29 (#223): implementation `partial`: the ledger with `saw:shell` and `saw:skill` shipped in v0.6.0-dev.34; the second slice of #186 is left.
- 2026-11-30: second slice wired (#186, v0.6.0-dev.36), no kernel change. `saw:file.read:<glob>` matches the glob against the read file's path in its repository, and a read is current only while the file's SHA-256 equals the one recorded with the line (a read of a file changed since is passed to `saw_fact` as not current and named: "but the file has changed since"); a read's subject is its absolute path, uncut. `saw:spawn:<type>` matches the spawn tool's `subagent_type`; `saw:tool:<name>` matches the tool name over every kind. `saw_since` (`cut`, `session`) and `saw_by` (`actor`, `session`) are refused on a rule with no `saw:`. `agents` is on pre-tool-use rules only (a stop rule is judged for the main conversation) and goes through the proved `guard::applies`: the type is the harness's `agent_type`, else `main` for a call with no `agent_id`; a subagent whose type is not told keeps the rule. Claude Code's hooks reference (checked 30 November 2026) sends `agent_type` on a subagent's calls and on a session started with `--agent`, and is silent on `agent_id` there. The guard log carries `actor` and `actor_type`. `session` is recorded, as given, on statements, cover rows and observations; `gate status` shows it.
- 2026-12-24 (#1193): a rewind takes credit and never an obligation; `mark` and `rewind` lines. `implementation: partial` until the kernel's mutants are calibrated.
