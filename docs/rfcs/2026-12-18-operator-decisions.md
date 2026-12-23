---
rfc: "2026-12-18-operator-decisions"
title: "Operator decisions: the ask tool, permission requests, auto mode and tool roots"
status: accepted
implementation: partial
authors: [Fable]
created: 2026-12-18
updated: 2026-12-22
issue: "https://github.com/writfold-dev/writfold/issues/543"
milestone: "Harness: backlog"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Operator decisions

The owner decided on 18 December 2026: a command may run outside the
sandbox, but only with the operator's permission. An auto mode keeps the
agent going without interruption; when it needs something like that, it
asks: the command and its context in a box, and the operator chooses. The
agent also needs a way to put a decision to the operator, with arrow keys
between options or a typed answer.

This RFC decides how the harness asks. It builds on the
[direction](2026-12-18-harness-direction.md),
[machinery](2026-12-18-harness-machinery.md),
[effect kernels](2026-12-18-harness-effect-kernels.md) and
[subagents](2026-12-18-subagents-and-tools.md) RFCs. It changes one of
their guarantees on purpose: an uncontained command was refused by default
with the owner's choice left open; it is now reachable, by one path, for
one exact call.

## Summary

There is one mechanism, the **operator queue**, and two things that enter
it.

- A **question** is a call to a new tool, `ask`: two to four options, an
  optional typed answer, one choice or several. The operator is the tool's
  worker. The answer is the call's result.
- A **permission request** is raised by the harness, never by a tool, when
  a call that no rule denies needs more than its agent holds: the network,
  a folder outside the work tree, no sandbox at all, or a step that is
  owed. The operator approves that exact call once, approves a stated
  command prefix for the session, or refuses.

Both are shown in one box in the live region, with a tab for each waiting
request in the order they were raised, and may be answered in any order
(amended 22 December 2026, [#966](https://github.com/writfold-dev/writfold/issues/966);
see [the amendment](#amendment-22-december-2026)). An answer is an input event: it is written to the
journal before it is applied, replayed from there, and never asked for
again. **Auto mode** is the default and means exactly this: what the agent
holds proceeds without a box, and nothing else does. No mode, repetition
or approval turns a rule's deny into anything but a deny.

Toolchains under the home folder are **declared read-only tool roots**,
accepted once by the operator, not a question per command.

## What other harnesses do

Read from their public documentation in December 2026. Each moves fast.
Where a page did not state something it is marked unverified.

| | Sandbox | Reaching toolchains under home | Approval | Model asks the operator |
|---|---|---|---|---|
| Codex CLI | bubblewrap and seccomp on Linux, Seatbelt on macOS [1] | Reads follow a permission profile (`read`, `write`, `deny` entries; deny wins); extra write roots in `writable_roots`, the documented example being `~/.pyenv/shims`; the environment is filtered by `shell_environment_policy` [2][3] | `on-request`, `never`, `granular`; asks to leave the workspace or use the network; `prefix_rule(pattern, decision=allow, prompt or forbidden)` files, strictest match wins; compound commands are split and each part checked; allowing in the terminal can write a rule [1][4] | unverified |
| Claude Code | bubblewrap or Seatbelt, opt-in [5] | Home is readable by default; credential folders are hidden; writes only to the working folders [6] | Modes from manual to auto; deny rules hold in every mode; a command that must leave the sandbox gets its own prompt marked unsandboxed [5][7] | `AskUserQuestion`: choices plus a free-text row; stays open until answered [8] |
| sandbox-runtime | bubblewrap or Seatbelt [9] | Reads open by default with `denyRead` and `allowRead` carve-outs; writes by allowlist [9] | not a harness | n/a |
| Gemini CLI | Docker, Podman, Seatbelt and others [10] | Nothing but the workspace unless mounted: `SANDBOX_MOUNTS`, read-only by default, or a custom image [10] | unverified | unverified |
| OpenCode | none [11] | The host is visible | `allow`, `ask`, `deny` per pattern; replies `once`, `always`, `reject`; a command that cannot be analysed needs whole-command approval that cannot be saved as a pattern [11] | a `question` tool: header, choices, a `multiple` flag, free text always allowed [12] |
| pi | none, by design: "full YOLO mode"; run it in a container [13] | The host is visible | No prompts | not stated |
| Aider, Goose | none found [14][15] | The host is visible | Confirm prompts; per-tool always, ask, never [15] | unverified |

Sources: [1] learn.chatgpt.com/docs/agent-approvals-security ·
[2] learn.chatgpt.com/docs/permissions ·
[3] learn.chatgpt.com/docs/config-file/config-advanced ·
[4] learn.chatgpt.com/docs/agent-configuration/rules ·
[5] code.claude.com/docs/en/sandboxing ·
[6] code.claude.com/docs/en/sandbox-reference.md ·
[7] code.claude.com/docs/en/permission-modes.md ·
[8] code.claude.com/docs/en/tools-reference.md ·
[9] github.com/anthropic-experimental/sandbox-runtime ·
[10] geminicli.com/docs/cli/sandbox/ ·
[11] opencode.ai/docs/permissions/ · [12] opencode.ai/docs/tools/ ·
[13] mariozechner.at/posts/2025-11-30-pi-coding-agent/ ·
[14] aider.chat/docs/config/options.html ·
[15] github.com/block/goose, documentation/docs/guides/managing-tools/tool-permissions.md

**Taken.** The question tool's shape (Claude Code, OpenCode). Once, session
or refuse as the replies (OpenCode). A command prefix as the unit of a
session approval, and no saved pattern for a command that cannot be
analysed (Codex, OpenCode). A reason string with a request to leave the
sandbox (Codex). Deny rules that hold in every mode (Claude Code).

**Not taken.** A classifier that approves on the operator's behalf. An
approval that is written into a project file. Home readable by default.
Pi's position that prompts are theatre is half right: a prompt that is
always answered yes protects nothing. That is the reason this design asks
rarely and, when it asks, shows exactly what will run.

**Further here.**

- An approval is an input to a proved kernel, bound to one call by its
  consult token. It cannot dispatch another call, and it cannot be used
  twice.
- A request names the least it needs. Leaving the sandbox is the last rung
  of four, and the box shows what that rung adds.
- A project file can only narrow. Only the operator widens.
- One box, a tab for each request, in a fixed order; the open tab never
  changes by itself under a key, and an answer names its request.
- Answers are journal events. A replay asks nothing, and a resumed session
  holds no approval by a command's words. Folder approvals are kept
  ([approvals by reach](2026-12-22-approvals-by-reach.md)).

## Proof obligations

Formalization comes first (owner rule). Nothing below is wired before its
row is proved or checked. Lean is not run in this RFC: the statements are
written here and in the issues, and each is proved, with its mutants, in
the issue that names it.

### 1. Kernels in `crates/writfold-core`

| Kernel | Inputs → output | Issue |
|---|---|---|
| `native::approval::standing` | `(mode, class of effect, declared standing) → Standing`, with `outside` never held | #544 |
| `native::approval::need` | `(site decision, the standings of the call's effects, operator present) → Decision` | #544 |
| `native::approval::settle` | `(Decision, Option<Answer>) → Decision` | #544 |
| `native::approval::covers` | `(a session approval, the call's reach, the call's argv or none) → bool` | #544 |
| `native::turn::step`, extended | a phase `Asking(call, consult)` and an input `Answered(consult, approved)` | #544 |
| `native::run::admit`, amended | `(worker, held, contained, reach asked, approved) → Admission`; the `Uncontained` policy input is removed | #547 |
| `native::asked::{raise, answer, withdraw}` | the operator queue: `(queue, request) → queue`; `(queue, request id) → (queue, taken)`; `(queue, agent) → queue` | #546 |
| `native::asked::{shape, choice}` | whether an `ask` call is well formed; whether an answer names what was offered | #549 |
| `native::grants`, extended | an eleventh effect `ask`; a second set, `askable`, narrowed by the same meet | #552 |

### 2. Theorems (Lean)

`Calculus.Approval`, new:

| Law | Statement |
|---|---|
| `auto_is_standing` | In auto mode an effect's standing is its declared standing: auto adds no approval and no question. |
| `mode_never_loosens` | For every mode, class and declared standing, the decision is at least as strict as the declared one. A mode can only add questions. |
| `outside_always_asks` | Whatever is declared and whatever the mode, the standing of `outside` is never `held`: its decision is never `pass`. |
| `rule_deny_stays` | `need .deny stands present = .deny`. No standing and no mode changes a rule's deny. |
| `need_pass_iff` | `need` passes exactly when the site passed and every effect the call needs is held. |
| `no_operator_never_asks` | With no operator present, `need` never answers `ask`: what would have been a question is a deny. |
| `approval_never_lifts_deny` | `settle .deny a = .deny` for every answer. With `rule_deny_stays` and the proved `deny_rule_never_escalates`: an answer never changes a rule's deny. |
| `pass_needs_answer` | `settle .ask a = .pass` exactly when `a` is `once` or `session`. No answer, a refusal or a dismissal never passes. |
| `compound_never_covered` | A command that is not one plain argv is covered by no session approval. |
| `cover_is_prefix` | A session approval covers an argv only if its words are a non-empty prefix of it, word for word. |
| `cover_same_reach` | A session approval covers only a call whose reach is at most the reach it was given for. Network does not cover outside. |
| `cover_includes_its_call` | The approval recorded from an answer on a call covers that call. |
| `project_never_widens` | The effective standing is the stricter of the project file's and the operator's: a project file never makes a call pass that the operator's standing would not (#550). |
| `empty_covers_nothing` | With no session approval by words in force, no words are covered. Resume starts there (`ResumeHoldsNothing`, modelled). |

`Calculus.Turn`, extended:

| Law | Statement |
|---|---|
| `asking_needs_ask` | The phase `Asking(c, k)` is entered only by `Judged(k, .ask)` while `c` is being judged under `k`. |
| `dispatch_needs_pass`, restated | `Dispatch(c)` answers only `Judged(k, .pass)` while judging `c` under `k`, or `Answered(k, true)` while asking about `c` under `k`. |
| `approval_names_its_call` | An `Answered(k', _)` with `k' ≠ k`, or in any phase but `Asking(_, k)`, changes nothing. |
| `approval_spent` | In every trace, between one `Answered(k, true)` and the next `Wants`, there is at most one `Dispatch`, and it is of the call `k` was assigned to. An approval is consumed once. |
| `refused_answer_refuses` | `Answered(k, false)`, the deadline and an interrupt each leave `Asking` without a `Dispatch`. |

`Calculus.Run`, amended:

| Law | Statement |
|---|---|
| `uncontained_needs_approval` | `admit … = .run w n false` only when the call asked for `outside` and `approved = true`. With `approval_names_its_call`: an uncontained run happens only with an approval that names that exact call. |
| `contained_when_not_asked` | A call that did not ask for `outside` runs contained or not at all. Missing containment is never a silent fall to an open run. |
| `reach_within_approval` | Every part of the admitted reach is held or approved; nothing is admitted that was not asked. |
| `readonly_root_never_written` | A declared tool root is `Landed.outside`: a change there is a violation (from #536). |

`Calculus.Asked`, new:

| Law | Statement |
|---|---|
| `answer_takes_only_the_named` | `answer q id fits` takes only the request named `id`, wherever it stands, and only if the answer fits it (the digest of the call it was shown for, or a choice its question offered). The others keep their order. |
| `unnamed_answer_changes_nothing` | An answer for no open request, or one that does not fit the request it names, leaves the queue unchanged. |
| `front_is_stable` | `raise` on a non-empty queue leaves its first request first. Nothing raised later comes in front. |
| `taken_were_raised`, `waiting_in_raise_order` | In every trace of `raise`, `answer` and `withdraw`, every request taken was raised, and what still waits is in the order it was raised. |
| `one_answer` | A request is taken at most once: after it is taken it is not in the queue, and identities are never reused. What was taken and what waits are together part of a permutation of what was raised. |
| `withdraw_only_theirs` | `withdraw q a` removes exactly agent `a`'s requests and keeps the order of the rest. |
| `shape_bounds` | An `ask` call is well formed only with two to four options, distinct non-empty labels, and bounded lengths. A malformed call is refused whole. |
| `answer_within_options` | A recorded choice names options that were offered: one of them for a single choice, a strictly increasing non-empty list for several; or it is a typed answer, and only where typing was offered. |

`Calculus.Grants`, extended:

| Law | Statement |
|---|---|
| `askable_narrow` | A child's `askable` set is the meet of what its spawn asked and its parent's, at any depth. |
| `request_within_askable` | A permission request is raised only for an effect its agent may ask for. Otherwise the call is denied with no box. |
| `ask_needs_ask` | An `ask` call by an agent without the `ask` effect is denied (an instance of `call_within_grants`, #478). |

Central statements, as they will be written (not yet compiled):

```lean
namespace Calculus.Approval
open Calculus (Decision)

inductive Standing where | held | ask | off
inductive Mode where | auto | confirm
/-- Reading; changing the work tree inside the sandbox; anything further. -/
inductive Class where | observe | change | reach | outside
inductive Answer where | once | session | refuse

def Standing.decision : Standing → Decision
  | .held => .pass | .ask => .ask | .off => .deny

def standing (m : Mode) (c : Class) (declared : Standing) : Standing :=
  match c, m, declared with
  | .outside, _, .held => .ask
  | .change, .confirm, .held => .ask
  | _, _, s => s

def need (site : Decision) (stands : List Standing) (present : Bool) : Decision :=
  let d := stands.foldl (fun acc s => Decision.join acc s.decision) site
  if d = .ask ∧ present = false then .deny else d

def settle (d : Decision) (a : Option Answer) : Decision :=
  match d, a with
  | .deny, _ => .deny
  | .pass, _ => .pass
  | .ask, some .once | .ask, some .session => .pass
  | .ask, some .refuse => .deny
  | .ask, none => .ask

theorem auto_is_standing (c : Class) (s : Standing) (h : c ≠ .outside) :
    standing .auto c s = s
theorem mode_never_loosens (m : Mode) (c : Class) (s : Standing) :
    Decision.join s.decision (standing m c s).decision = (standing m c s).decision
theorem outside_always_asks (m : Mode) (s : Standing) :
    (standing m .outside s).decision ≠ .pass
theorem rule_deny_stays (stands : List Standing) (present : Bool) :
    need .deny stands present = .deny
theorem need_pass_iff (site : Decision) (stands : List Standing) (present : Bool) :
    need site stands present = .pass ↔ site = .pass ∧ ∀ s ∈ stands, s = .held
theorem no_operator_never_asks (site : Decision) (stands : List Standing) :
    need site stands false ≠ .ask
theorem approval_never_lifts_deny (a : Option Answer) : settle .deny a = .deny
theorem pass_needs_answer (a : Option Answer) :
    settle .ask a = .pass ↔ a = some .once ∨ a = some .session

end Calculus.Approval

namespace Calculus.Asked

/-- Whether an answer naming `id` takes the queued request `entry`. -/
def takes (entry id : Nat) (fits : Bool) : Bool := entry == id && fits

/-- The request the answer takes leaves; the others keep their order. -/
def answer (q : List Req) (id : Nat) (fits : Req → Bool) : List Req × Option Req :=
  match q with
  | [] => ([], none)
  | r :: rest =>
    if takes r.id id (fits r) then (rest, some r)
    else (r :: (answer rest id fits).1, (answer rest id fits).2)

theorem answer_takes_only_the_named (q : List Req) (id : Nat) (fits : Req → Bool) (r : Req)
    (h : (answer q id fits).2 = some r) :
    takes r.id id (fits r) = true ∧ r.id = id ∧ fits r = true ∧
    (∃ before after, q = before ++ r :: after ∧ (answer q id fits).1 = before ++ after) ∧
    ((q.map Req.id).Nodup → ∀ s ∈ (answer q id fits).1, s.id ≠ id)

end Calculus.Asked
```

Mutants that must break them: `settle` passing on `none`; `settle` passing
a deny on `once`; `standing` returning `held` for `outside`; `need`
ignoring the site decision; `need` answering `ask` with no operator;
`covers` comparing fewer words than the approval has; `covers` ignoring
the reach; `covers` accepting no argv; `answer` taking a request it does
not name, or does not fit, or reordering the rest; `raise` at the front; `admit` running uncontained on missing
containment without the call asking; `admit` ignoring `approved`; the turn
step dispatching on `Answered` outside `Asking`, or for another token.

### 3. Protocol model (TLA+, with mutants and probes)

`spec/HarnessAsk.tla` (new, #545): two agents, each raising a question and
a permission request; an operator who answers, refuses, dismisses, answers
late and answers twice; an agent stopped while its request waits; a
session approval; a crash and a resume.

| Invariant | Says | Mutant that must break it |
|---|---|---|
| `AnswerIsNamed` | An answer is applied only to the open request it names | `AnswerByPlace` (an answer goes to whatever is in front when it arrives) |
| `OnlyNamedLeaves` | An answer takes its request and leaves the others, in their order | `TakeAhead` (it also drops every request ahead of the one it names) |
| `FrontStable` | The request in front changes only by its answer or its agent's end | `Preempt` |
| `ApprovalOnce` | One approval, at most one dispatch, of the call it named | `ReuseApproval` |
| `DenyStays` | A call a rule denied is never dispatched | `AskOnDeny` |
| `NoOrphanBox` | No request of an ended agent is open or queued | `KeepOnStop` |
| `NeverReasked` | A request answered before a crash is not open after resume; a request open at a crash is closed, not shown again | `ReopenOnResume` |
| `ResumeHoldsNothing` | After resume no session approval by words is in force | `KeepOnResume` |
| Liveness | If the operator keeps answering, every request is answered or withdrawn | |

### 4. What stays tested and not proved

Parsing a command into one plain argv; reading the two harness files;
resolving and binding tool roots; the box itself (layout, keys, the
arming delay, escaping) as a pure reducer with property and PTY tests;
the journal lines; desktop notification. Each is in the issue that builds
it.

### 5. Laws, words and sites

New calculus operations under law S: `Calculus.Approval` and
`Calculus.Asked`, and additions to `Calculus.Turn`, `Calculus.Run` and
`Calculus.Grants`, each linked in `laws/laws.toml` in the commit that adds
it. No site is added: a permission request is raised at `pre-tool`, and
`ask` passes `pre-tool` and `post-tool` like any call. Words printed for
the first time (`approved once`, `approved for this session`, `refused by
the operator`, `answered by the operator`, `unanswered`, `outside the
sandbox`, `no operator`) get claims-register rows with the change that
prints them from real state. New formats: `.writfold/harness.toml`
(`writfold-harness/1`) and the operator's file of the same schema.

## Design

### What proceeds, what asks, what is refused

Every call gets one of three answers before it runs. They are computed in
a fixed order, and the first two never move.

1. **The rules.** The site's decision, as today. A rule's deny ends here.
2. **The standing of each effect the call needs**, for its agent: `held`,
   `ask` or `off`. The call's decision is the strictest of the rule's and
   these (`need`).
3. **The operator**, only if the result is `ask` and there is one.

| The call | Class | Default standing |
|---|---|---|
| `read`, `search`, reading `kb` verbs, `skill` | observe | held |
| `edit`; `run` in the sandbox, writing the work tree; `kb gate run`; `spawn`; `mail`; `ask` | change | held |
| `run` with the network; `run` with a named folder outside the tree, read or write; deliver and publish (#469) | reach | ask |
| `run` outside the sandbox | outside | ask, and never held |
| a call refused for something owed, the same way, twice (#483) | | ask |

`off` is available for every row. The network and publishing may be
declared `held` by the operator. `outside` may not: the only way to an
open run is an answer.

### Auto mode

**Auto is the default.** It is the table above read literally: what is
held proceeds with no box, what is `ask` raises one, what is `off` or
denied is refused. Auto never answers for the operator
(`auto_is_standing`). There is no classifier and no timeout that approves.

**Confirm** is the other mode: `change` calls ask as well. It exists for
watching a session closely, and it can only add questions
(`mode_never_loosens`). `Shift+Tab` switches; the switch is a journal
event and the status line names the mode when it is not auto.

**Always asks, in either mode:** outside the sandbox; the network and
outside folders unless the operator declared them held; a step owed and
refused twice; an `ask` call's own question.

**Never asks:** a rule's deny (`rule_deny_stays`,
`deny_rule_never_escalates`); an effect that is `off`; an agent that may
not ask for that effect (`request_within_askable`); a session with no
operator: `--script`, a pipe, or no terminal. There a question is a
refusal with `next: none without an operator` (`no_operator_never_asks`),
and an `ask` call returns `unanswered: no operator`.

While a request waits, only its call waits. Other calls of the step and
other agents carry on. A wait has no deadline unless `ask.wait_s` sets
one; at the deadline the call is refused, never passed.

### Permission requests

**The reach ladder.** A `run` call asks for the least that would work, by
argument:

| Argument | Adds to the sandbox | The box says |
|---|---|---|
| `"network": true` | the network | reaches the network; still sees only the work tree |
| `"read": ["~/.config/gh"]` | that folder, read-only | can read that folder |
| `"write": ["~/.cargo/registry"]` | that folder, writable | can change that folder; changes there are listed after |
| `"outside": true` | everything | runs as you: reads and writes whatever your account can, the network included; changes outside the work tree are not observed |

Each needs `"why"`, one sentence, shown as the agent's words and nothing
more. A refusal for missing reach names the next rung, so a model that
needs the network asks for the network. A call never falls to a wider
rung by itself, and a machine without bubblewrap does not turn `run` into
an open run: the call is refused and the model may ask for `outside`
(`contained_when_not_asked`).

**The box** shows, in this order: who asks; the command, exactly the bytes
that will run; the folder; the agent's reason; what this rung adds; and
what the command would have had without it. Control characters and
direction overrides are shown escaped. A command is never cut: a long one
scrolls inside the box, and the approving choices are offered once its
last row has been on screen. What is shown is rendered from the `Call`
the permit will carry, and the approval's journal line holds that call's
digest.

**The answers.**

| Choice | Key | Does |
|---|---|---|
| Yes, this call, once | `1` `y` | `Answered(k, true)`: this call is dispatched; nothing else is |
| Yes, for this session: commands that start with … | `2` | The same, and a session approval is recorded for that prefix and this reach |
| No | `3` `n` `Esc` | The call is refused: `refused by the operator` |
| No, and say what to do instead | `4`, type | The same, and the typed text is in the refusal, marked as the operator's |

**A session approval** is a command prefix and a reach. It is offered
only when the command is one plain argv: words, with no operator, no
substitution, no redirection and no glob. Such a command is run without a
shell, so what was matched is what runs. Anything else can only be
approved once (`compound_never_covered`). The host proposes the prefix:
the words before the first one that starts with `-` or contains `/` or
`=`, and at least two words for `outside`. `[` and `]` shorten and
lengthen it within the command. A later call that is covered proceeds and
says so in its trailer (`approved=session:#41`). Session approvals are
listed and revoked with `/approvals`, belong to the session, are never
written to a file, and are gone on resume, as the
[session authority RFC](2026-12-16-session-authority.md) requires. (Since
[approvals by reach](2026-12-22-approvals-by-reach.md) this holds for
approvals by words; folder approvals are kept over a resume.)

**An owed step.** The existing question after two refusals for the same
owed thing (#483) is a permission request of kind `owed`. Its choices are
once and no; there is no session form.

**Only the operator widens.** `.writfold/harness.toml` is in the
repository and under the policy pin. It can set an effect to `ask` or
`off`, name prefixes that are never run outside, and declare tool roots.
It cannot set anything to `held`. The operator's own file
(`~/.config/writfold/harness.toml`, never read from a repository) may hold
the network or publishing. The effective standing is the stricter of the
two. So cloning a repository never grants it anything.

### The `ask` tool

```text
ask QUESTION {"options": [{"label": "…", "says": "…"}, …],
              "many": false, "typed": true}
```

- Two to four options; labels distinct and at most 60 cells; `says` at
  most 160; the question at most 300. A malformed call is refused, never
  repaired (`shape_bounds`).
- `many` lets the operator pick several. `typed`, on by default, adds a
  last row where an answer is typed.
- One question a call. Several questions are several calls in one step
  (#523), queued in the order the model wrote them.
- The call is judged at `pre-tool`, so a rule can deny it. Its effect is
  `ask`, which a profile may withhold from a child.
- Dispatching it raises the request. The operator is the worker: the call
  is running while the box is open, and the answer is its outcome,
  recorded at `post-tool` and released like any result.

The result is the answer and a host-written trailer:

```text
● Ask(Which default should the loader fall back to?)
  ⎿ answered by the operator: 2. 5 ms, and 50 ms in tests
  ⎿ # answered=operator choice=2/3 source=operator:ask#3 record=ledger:7f3a9c#21
```

A typed answer is given whole, marked `the operator wrote:`. It carries
the operator's authority, unlike mail, which is data. `Esc` dismisses:
the result is `unanswered: dismissed by the operator`, and the model
decides again. That is not an interrupt. With no box open, `Esc`
interrupts as before.

### The box

The box takes the place of the prompt band in the live region, above the
boxed status line. Agent rows stay under the status line. Text the
operator was typing is kept and comes back when the box closes. It is
drawn as [the approval box page](../design/approval.md) shows it.

**Tabs.** The box's first row has a filled tab for each waiting request,
in queue order: a sign, the agent, the kind. The signs say what the fills
say (`!` a permission, `?` a question, `✓` a kept yes or answer, `✗` a
kept no). A new request joins at the right with the word `new`; the open
tab, its focused row and what `Enter` does stay the same. A withdrawn
request loses its tab and its kept answer.

**Choices.** A permission has Yes, No and Other, and opens on No. Other
refuses the call and gives the agent the typed words. A question lists its
options, with a checkbox on each when several can be picked. Anything
wider than this one call is its own checkbox under "Wider than this call",
empty at first: a tick approves nothing, the Yes row says what it would
grant, and only Yes sends it. Today that is one checkbox, "This command"
for the session. The network and a folder for the session are not offered
until [#937](https://github.com/writfold-dev/writfold/issues/937) decides
them.

**One or several.** A box that opened with one request sends the answer on
`Enter`; when that request has gone and others have arrived, the box opens
again on what waits. A box that opened with several keeps each answer in
its tab, moves to the next open one, and sends nothing before Submit on the
Review tab. Review lists each request with its decision, the whole command
or question, how wide the answer is and the typed words; one with no
answer is listed as waiting and stays in the queue. Submit sends each kept
answer once, as its own answer event naming its request and the digest of
the call it was shown for.

| Key | Does |
|---|---|
| `←` `→`, `Tab` `Shift+Tab` | Open the request to the left or right, or Review; answers nothing. While typing, `←` `→` stay in the text |
| `↑` `↓` `j` `k` | Move between the choices and the checkboxes |
| `Space` | Tick or untick the focused checkbox |
| `Enter` | What the last row says: send, keep, tick or submit |
| `1`–`9` | Pick that choice, tick that checkbox, or start typing in Other |
| `y` `n` `o` | A permission: yes as its row reads, no, Other |
| `[` `]` | On "This command": fewer words, more words |
| `Esc` | The safe answer: no, or dismissed. On Review: back |
| `Ctrl+O` | The whole request in the pager |

A command is never cut: it wraps, a line break in it is a new row, and one
taller than the box scrolls, with Yes off until its last row was shown.

Four rules keep a key from answering what the operator did not read.

- **An answer names its request.** It takes that request and no other
  (`answer_takes_only_the_named`), and only if it is one for the call the
  box showed. An answer for a request that is gone changes nothing.
- **The open tab never changes by itself.** A new request joins at the
  right (`front_is_stable`). The tab changes only by the operator's key, by
  the answer that was just kept or sent, or because its request was
  withdrawn.
- **Armed after it is seen, and not while the operator types**
  ([#970](https://github.com/writfold-dev/writfold/issues/970)). A box that
  opens takes no key until 300 ms after its first frame and one second
  after the last key typed into the prompt; until then keys go to the
  prompt's text, where they were headed, and the box says so. A tab that
  opens by itself (after a kept or sent answer, or a withdrawal) takes no
  key for 300 ms. If the prompt holds a draft when the box opens, a letter
  or digit only moves the focus, and `Enter` confirms. A tick is an event,
  so all of this replays.
- **A permission opens on No**, so `Enter` alone never approves. A call
  outside the sandbox or a publish is never approved by one key: `y` and
  `1` move to Yes, and `Enter` confirms it.

The box is a pure reducer in the view crate, `(Box, Key, Requests) → (Box,
replies)`. Moving, ticking, typing and changing tabs return nothing and the
engine has no event for them, so the picker's noninterference argument
applies unchanged. A press on a row focuses it and a second confirms, while
mouse reporting is on (#530). When a box opens and the terminal has been
idle, the harness rings the bell once and sets the title; a setting turns
that off (#480).

### Subagents

- **Questions.** A child with the `ask` effect may ask. The parent is
  waiting in its spawn call and cannot answer, so the question goes to the
  operator. `ask` narrows like every effect, so a child can ask only if
  every agent above it can (`narrow_trans`): that is what routing through
  the tree amounts to, with no hops to model.
- **Permission.** A child may raise a request only for an effect in its
  `askable` set, which is the meet of what its spawn asked and its
  parent's (`askable_narrow`). The default for a child is empty: a
  reviewer that hits a refusal is refused and never opens a box.
- **Labelled.** The box's head is the agent's address (`main/tester`),
  host-assigned (#528). The agent's row says `waiting for the operator`,
  or `asked · 2nd in line`.
- **One queue for the session**, in the order the engine took the events
  that raised them. That order is the journal's, so a replay has the same
  queue. The parent never sees it: results still return in call order
  (`release_in_call_order`).
- **A session approval covers the session**: any agent that may ask for
  that effect. It is the operator's, not the child's, and it does not
  enter a child's grants.
- **Stopping an agent withdraws its requests** (`withdraw_only_theirs`,
  `NoOrphanBox`), at every depth (#529).

### Journal and resume

`Event::OperatorAnswer { request, answer }` and `Event::Mode` are events
like any other: written before they are applied, replayed through
`Engine::step`. The engine raises a request with `Command::Ask`; under
replay the edge shows nothing. On resume:

- a request that was open is closed: an `ask` call returns `unanswered:
  the session ended`, a permission request refuses its call. Neither is
  shown again (`NeverReasked`). The model may ask again as a new call;
- an approved call with no intent line never ran and is not run;
- an approved call with an intent and no outcome is uncertain, as any
  call is (#470);
- no session approval by words is in force (`ResumeHoldsNothing`); folder
  approvals are kept ([approvals by reach](2026-12-22-approvals-by-reach.md)).

### Tool roots

**Decision: declared read-only roots, accepted once. Not a question per
command.**

```toml
# .writfold/harness.toml
schema = "writfold-harness/1"

[run]
tools = ["~/.cargo/bin", "~/.rustup", "~/.cargo/registry", "~/.cargo/git"]
env = ["CARGO_HOME", "RUSTUP_HOME"]
```

Each root is bound read-only at its own path inside the sandbox, `PATH`
gains each root that is or holds a `bin`, and the named variables pass
through. Nothing else of the home folder appears. The list is under the
policy pin. Because it widens what a contained command can read, it takes
effect only when the operator has accepted those exact bytes: one box,
the first time a session starts in that repository on that machine, and
again only if the list changes. The acceptance is the operator's private
state, keyed by the list's digest. A root that is the home folder itself,
or that contains the work tree, is refused. Credential files inside an
accepted root (`credentials.toml`, `.npmrc`, `.netrc`, `auth.json`) are
masked. The operator's own file may list roots too, and needs no box.

Why not ask each time:

- **The answer would always be yes.** `cargo test` is the commonest
  command in a session. A box that is always approved teaches the hand to
  approve, and then the box that matters is approved the same way.
- **Asking means leaving the sandbox.** The other route to `~/.cargo` is
  `outside`, which gives up containment and attribution for the command
  run most often. A read-only root keeps both.
- **It is the same on every run.** A declared list is data under the pin:
  the sandbox is the same for every command, for a child, and on replay. A
  child cannot ask at all by default.
- **It is what the sandboxed harnesses do.** Codex takes extra roots from
  configuration (`writable_roots`, profile `read` entries) and Gemini CLI
  from `SANDBOX_MOUNTS`, read-only by default. Claude Code and
  sandbox-runtime leave home readable and hide credential folders. Pi,
  OpenCode and Aider have no sandbox, so the question does not arise.
  None asks per command. Writfold hides home, which is stricter than any
  of them, so it needs the list; accepting it once is what a project file
  that cannot widen requires.

A fetch that must write the registry is the ladder's business: `"network":
true, "write": ["~/.cargo/registry"]`, approved once or for the session.

## Compatibility and reversibility

Writfold has no users and nothing is kept for compatibility. `admit`
loses its `Uncontained` input in the commit that proves the amended laws;
`contained_unless_granted` and `refuse_mode_contained` are replaced by
`uncontained_needs_approval` and `contained_when_not_asked`, with their
`laws.toml` rows, mutants and claims rows. The engine's notice `call N
waits for the operator's answer` becomes a `Command::Ask`. Reverting is
removing the tool and the two modes: without them every `ask` standing is
a deny, which is today's behaviour.

## Alternatives

- **A classifier that approves in auto mode.** Rejected: a model's
  judgement would stand where the operator's is required, and it is not
  the same on replay.
- **Approvals saved to the project.** Rejected: a repository would then
  be able to approve itself for the next person who clones it.
- **Patterns over shell text** (`npm test:*`). Rejected for a session
  approval: matching text that a shell will parse again is where bypasses
  live. A plain argv run without a shell has nothing to reparse.
- **A session approval for any command, compound included.** Rejected
  with OpenCode's reasoning: what cannot be analysed is approved whole,
  once.
- **Fall back to an open run when a contained one fails.** Rejected: a
  failure inside the sandbox is a result. Widening is a new call the model
  makes and the operator sees.
- **Questions routed to the parent model.** Rejected: under structured
  spawn the parent is waiting, and a model answering for the operator is
  the thing this RFC exists to avoid.
- **Several boxes, or the newest in front.** Rejected: a box that appears
  under a key press takes an answer meant for another. Tabs are one box and
  differ in the point that matters: the focused request never changes by
  itself, so a key cannot land on a request that arrived under it.
- **Submit only the unbroken run from the front**, keeping the law that an
  answer takes the first request. Rejected: an operator who answers the
  third tab and leaves the first would have the answer held or dropped, and
  the box would be showing a decision it cannot send.
- **Ask for the toolchain each time; or make home readable.** Rejected
  above.
- **Several questions in one `ask` call** (as Claude Code allows).
  Rejected: several calls in a step do the same with no second shape.

## Rollout

Each step is safe alone, and each issue says what is proved first.

| Step | Issue | Milestone |
|---|---|---|
| Prove `Calculus.Approval` and the turn's `Asking` phase | #544 | Harness 2 |
| Model the operator queue | #545 | Harness 2 |
| The queue in the engine; answers in the journal; closed on resume | #546 | Harness 2 |
| `run`: the reach ladder and an approved open run | #547 | Harness 2 |
| Tool roots, declared and accepted once (takes the item from #536) | #548 | Harness 2 |
| The `ask` tool | #549 | Harness 3 |
| Auto and confirm; the two harness files; a project file never widens | #550 | Harness 3 |
| The decision box in the live region | #551 | Harness 3 |
| Children ask: `ask`, `askable`, labels, one queue | #552 | Harness 4 |

The first provider is OpenAI (owner, 18 December 2026; #454). `ask`'s
arguments are one JSON object with a closed schema, so they fit a strict
function tool; nothing here depends on the provider. The box waits for the
picker's renderer work (#530) and uses its reducer pattern; stopping an
agent with a request open needs #529.

Mocks: [writfold.dev/decisions.html](https://writfold.dev/decisions.html).

## Amendment, 22 December 2026

The box has tabs ([#966](https://github.com/writfold-dev/writfold/issues/966),
owner's direction), so requests are answered in any order. What changed:

- `answer_needs_front` (an answer takes a request only if it is the first)
  is replaced by `answer_takes_only_the_named` and
  `unnamed_answer_changes_nothing`; `answered_in_queue_order` by
  `taken_were_raised` and `waiting_in_raise_order`. `front_is_stable`,
  `one_answer` and `withdraw_only_theirs` stand.
- The model's `AnswerIsFront` is `AnswerIsNamed`, and `OneBox` (one request
  open) is replaced by `OnlyNamedLeaves`: every waiting request is open.
- "The box" and its key table, above. `Tab` now moves between requests;
  `o` goes to the typed words.
- The arming rule also waits while the operator types
  ([#970](https://github.com/writfold-dev/writfold/issues/970)).

The queue, law and model land first; the box follows in its own change.

## Open questions for the owner

1. **Is auto the default?** Decided here as yes, with confirm as the
   stricter mode.
2. **May the operator hold the network?** Decided here as yes, in the
   operator's own file only. The stricter choice is `ask` always.
3. **Session approvals for `outside`.** Allowed here for a plain argv
   prefix of at least two words (`gh pr`). The stricter choice is once
   only, at the cost of a box for every `gh` call.
4. **A typed answer to a child.** It goes to the child as the operator's
   words. Should the parent see it in the child's report? Today: only if
   the child repeats it; the transcript has it.
5. **Masked files.** The list of credential names inside a tool root is a
   guess. Should a project be able to add to it (narrowing, so allowed),
   and should masking fail closed when a root holds a file that looks like
   a key?

## Decision log

- 2026-12-22: Owner: the box has filled tabs, answered in any order; see
  the amendment.
- 2026-12-18: Owner decision: commands outside the sandbox are allowed
  with the operator's permission; an auto mode keeps going and asks when
  it needs that; the agent can put a decision to the operator with arrow
  navigation or a typed answer. Designed as set out here.
- 2026-12-18: Owner on tool roots: research what other open-source
  harnesses do. Researched (table above). Decided: declared read-only
  roots accepted once, not a question per command. This settles open
  question 3 of the subagents RFC and takes the toolchain item from #536.
- 2026-12-18: Owner decisions on the subagents RFC, recorded here as
  given: mouse reporting while agent rows show is accepted; the default
  limits (20 requests, depth 2, 8 live children) are accepted; a child
  holding the gate effect may write a gate receipt; detached children stay
  deferred.
- 2026-12-18: The first provider is OpenAI (owner; #454).
- 2026-12-18: Accepted under the owner's accept-by-default rule and the
  owner's blanket approval of the same day. The owner reviews, amends or
  rejects afterwards.
- 2026-12-18: The [final design](2026-12-18-harness-final-design.md)
  settles three things here. Every permission box starts on No, not only
  the one for `outside`. The box for an owed step shows the call's own
  rows. And an approval of an owed step meets nothing: two laws join
  `Calculus.Approval` in #544, `approval_meets_nothing` (an answer records
  no witness, so the rule still refuses the next call it matches) and
  `passed_owed_not_settled` (a turn that passed an owed step by approval
  does not end settled until the step is met). A rule's own deny is
  untouched: no approval reaches it.
- 2026-12-22: amended by [approvals by reach](2026-12-22-approvals-by-reach.md):
  a session approval may be scoped by what a call reaches (folders shown
  read-only, later hosts) and not only by its words; `admit` takes an
  approval per rung; the box says why it asks and why a session answer is
  or is not offered.
