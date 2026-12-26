---
rfc: "2026-12-24-one-authority"
title: "One authority: every call is decided by one proved function, and a tool reads only its permit"
status: accepted
implementation: not-started
authors: [Fable]
created: 2026-12-24
updated: 2026-12-24
issue: "https://github.com/writfold-dev/writfold/issues/1345"
milestone: null
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: One authority

## Summary

Whether an agent's call may happen is decided today in many places, in six
vocabularies, and nowhere is "nobody said anything" told apart from
"somebody said no". The mode `open` needs exactly that difference, so making
it open meant finding each place, and one was found by accident: `web` is
refused in every mode when the operator's file lists no origin.

This RFC puts the decision in one place.

1. **One vocabulary.** Every effect a call can have is an `Effect`: an act,
   how far its target lies, and the target's name.
2. **One authority.** What a session holds is a list of statements. Each
   says `No`, `Ask` or `Hold` about a scope of effects and names who said
   it. A mode, a line of a file, an answer, a rule's deny and a child's
   missing right are each a statement and nothing else.
3. **One function.** `decide(statements, effect)` gives held, ask or refused
   and who said so. It is proved in Lean. Every site calls it.
4. **One carrier.** A tool says the effects of a call before it runs, and it
   does not compile otherwise. The engine decides them and hands the tool a
   permit that lists what was held. A tool reads its permit and nothing
   else: no mode, no file, no table of its own.

`open` is then one statement, "hold everything", by the operator. It refuses
only where a `No` covers the effect, and it needs no line in any tool. A new
tool is covered the day it is written.

It amends the [approval modes RFC](2026-12-24-approval-modes.md) ("Open",
"Proof obligations") and [approvals by reach](2026-12-22-approvals-by-reach.md)
(the rungs become effects). The modes, their table and their switching do
not change.

## Motivation

### Where a call is decided today

Read on `join/91.2` and on the merged `open`
([#1298](https://github.com/writfold-dev/writfold/issues/1298)). `H` is
`crates/writfold-harness/src`, `A` is `apps/writfold-agent/src`, `C` is
`crates/writfold-core/src/native`.

| Decision | Made in | Reads |
|---|---|---|
| What a call reaches for | `H/standings.rs` `reaches` | the call's JSON by substring (`"network":true`), a second reader beside the tool's own parser |
| Whether a rule allows it | Core's guard, at the site | policy |
| Whether the agent holds the effect | `C/grants.rs` `within` | grants, a child's as the meet |
| The standing of each reach | `C/approval.rs` `standing`, `worded`, `effective`, `need`; `H/engine/questions.rs` `stood` | mode, two files |
| `[outside] never` | `H/standings.rs` `forbidden_outside`, `H/engine/questions.rs` `needed` | project file, and the mode |
| A web origin | `C/web.rs` `allowed`, `H/engine/questions.rs` `web_refusal`; again in `A/session.rs` `web_tool`, fixed at session start; again per redirect in `writfold-fetch` | two lists |
| Whether an earlier answer covers it | `C/approval.rs` `covers`, `covers_folders`, `covers_hosts`; `C/web.rs` `covers`; `H/engine/approvals.rs`, `approvals/folders.rs`, `approvals/web_cover.rs` | three lists of answers |
| How a command starts | `A/tools/run.rs` `admitted`, from side tables `given` and `approvals`, then `C/run.rs` `admit` | `Rights { held, answered, open }`, a `cleared` flag |
| How a gate's command starts | `C/run.rs` `gate_plan`; `A/tools/kb.rs` `network_approved`, from side tables of its own | the door, grants |
| A path beyond the work tree | `A/tools/edit.rs`, `edit/create.rs`, `read.rs`, `search.rs`, each by itself | the tree |
| The reserved places | `A/tools/edit.rs`, `edit/create.rs`; `C/run.rs` `violates` | the tree |
| A child's model | `C/model.rs`, `H/engine/children.rs` | `[model] children` |
| The boxes of tool roots | `A/roots/offer.rs`, `offer/first.rs`, `live/offer.rs` | accepted roots |
| The mode | `C/mode.rs`, `H/engine/moded.rs` | flags, two files |

The vocabularies of one thing: `tool::Kind` (13 kinds), `grants::Effect`
(14), `approval::Class` (6), `standings::Reach` (8), `approval::Reach` (2)
and `run::Reach` with `run::Approved` (4 rungs each).

The engine decides once, and then tools decide again from what they were
told on the side. `Run` keeps a map of rights and a set of approvals per
call because `Tool::run` takes neither. The merged `open` reaches two of
these places: `Engine::needed` and `Rights.open`, which `run` turns into
`unsandboxed`. The others never hear of the mode.

### What that cost

The audit of every question and refusal in `open`, made after it was merged,
found five that are still in the way: a web origin on no list; `kb gate run`
through the agent, still contained and refused without declared outputs;
`edit`, `create`, `read` and `search` beyond the work tree; the two boxes of
tool roots; and a child's model that is not on a list. None is a decision
that somebody made. Each is a place that reads "nothing was configured" as
"no".

### What others settled

Read from their public documentation on 24 December 2026, only where it
settles a point of this design.

| Source | What it settles here |
|---|---|
| Object capabilities and macaroons [1] | A holder passes authority on only narrowed, by adding conditions. A child's authority is its parent's list with statements appended, and no statement a child can append widens. |
| Biscuit [2] | Later blocks of a token "contain checks that reduce the token's scope"; allow and deny policies are tried in order and no match fails. The same split: who may add facts that widen is fixed by the issuer. |
| Cedar [3] | "If any `forbid` policy evaluates to `true`, then the final result is `Deny`", and the answer carries the determining policies. A no that dominates, and an answer that names who said so, are a known and small combining rule; Cedar's is verified in Lean. |
| Zanzibar [4] | Decisions "respect causal ordering of user actions". A check is made against one snapshot; here the permit is that snapshot for one call. |
| OAuth scopes and fine-grained access tokens [5] | A scope is a kind with a target, and a token never exceeds its issuer. This is the shape of a statement's scope and of the file grammar in step (e). |
| Claude Code [6][7] | Rules are tried deny, then ask, then allow, and "deny rules block in every mode, including `bypassPermissions`". An explicit ask rule still prompts there. Writfold's `open` holds a declared `ask`; see the owner's question 2. |
| Codex CLI [8] | Two axes, a sandbox and an approval policy, set separately. Here the sandbox is not an axis: a command is contained wherever its authority does not already hold a free run. |

## Behaviour

### What a person sees

- **In `open`** nothing is asked, and nothing is refused because a file is
  silent. Refused, with the one who said so in the refusal:

  | Still refused in `open` | Said by |
  |---|---|
  | What a rule denies; a guard route at the publish site | the rule |
  | An effect a file turns `off` | the operator's file or the project's |
  | An origin a project's web list leaves out | the project |
  | A write to `.git`, `.writfold/` or the KB by `edit` or `create` | Writfold |
  | What a child was not given, in `open` or where it may not ask | its parent |
  | A stop that still owes a gate | the plan |

  A command under a project's `[outside] never` is not refused. It runs in
  the sandbox, and its result begins with one line: `ran in the sandbox:
  this project says never outside for git push`. The same line is printed
  for any wider form of a call that a `No` took away.

  A command runs with no sandbox only where no `No` covers anything a
  command with no sandbox can do. With `network = "off"`, `change`,
  `folders`, `publish`, `deliver` or `commit` turned off by either file, or
  for a child that lacks one of those rights, a command in `open` runs in
  the sandbox with what is not turned off, and says `ran in the sandbox:
  your harness file turns the network off`. A call that says `"outside":
  true` is then refused before any box, in every mode: today it is asked
  about, and a yes runs it with the network.

  Outside `open`, what a child was not given is a question to the operator
  for that one call, where the child may ask. The box names the agent and
  what it was started without, and offers this call only. A yes gives it
  for that call: not for the session, and not to a child of that child. A
  file's `off` still refuses, and where the child may not ask or nobody is
  there, it is refused. In `open` nothing is asked, so the child does
  without: `open` gives a child no more than its parent gave it. No answer
  gives such a child a command with no sandbox.
- **A refusal** names who said no and what would change it, from one table:

  ```text
  Web(https://example.org/page)
  ✗ refused at pre-tool
  this project's harness file lists the web origins it allows, and https://example.org is not one
  next: do without it; only the project's own file can add an origin
  ```
- **A box** says, for each thing it asks, why it is asked: `nobody has said;
  auto asks beyond the work tree`, `your harness file says ask`, `this
  project says ask`, `confirm asks before every change`.
- **`/mode`** shows for each effect what is asked now and who says so. It
  reads the same statements the decision reads, so it cannot disagree with
  what happens.
- **The journal** holds each call's effects as they were classified, and for
  each the word and who said it. The record of what ran unasked
  ([#1300](https://github.com/writfold-dev/writfold/issues/1300)) reads that.

### What changes outside `open`

Each follows from the vocabulary and is not a case of its own.

- A web origin on no list is asked about, once a session for that origin
  ([#1339](https://github.com/writfold-dev/writfold/issues/1339)). With no
  operator present it is refused, as any question is.
- `edit`, `create`, `read` and `search` take a path beyond the work tree and
  ask: a folder to read once a session, a write every time or as a work
  folder. Today they refuse, and the model goes to `run` for the same file.
  A path in a folder the session already shows is covered by that folder's
  answer and asks nothing
  ([#1316](https://github.com/writfold-dev/writfold/issues/1316)). This
  amends the acceptance of
  [#1052](https://github.com/writfold-dev/writfold/issues/1052), where a
  model's `read` of an absolute path, of `../x` or through a link out of the
  tree is "refused exactly as before".
- So a model can raise a box for a folder that may hold a sign-in by asking
  for it. That box starts on No, says what the folder is, and offers this
  call only, never the session. It is the box a `run` with that folder
  raises today.
- A path the operator pastes or types after `@` is not a call. It still
  reads nothing and asks nothing until it is chosen by its row
  ([#1052](https://github.com/writfold-dev/writfold/issues/1052)); the
  composer's rules are not changed here.
- A child's model that is not on `[model] children` is asked about at first
  use. Today it is refused.
- A child on another provider than the session's is a second question, and
  it is [#1125](https://github.com/writfold-dev/writfold/issues/1125)'s as
  decided there: the company would receive what the child reads; the box
  starts on No and has `Yes for this session` and a tick for this project.
  It is the effect `Send`. Both must hold, the model and the provider, and
  one box asks both. In `open` such a child starts with no question, and its
  row names the company that receives the content; an explicit no in either
  file still refuses it.
- `kb stale` and `kb check` called by an agent start the installed checker
  programs in the sandbox, each as a command is. Today they start them with
  no sandbox and with the network in every mode
  ([#1280](https://github.com/writfold-dev/writfold/issues/1280)). The
  verdicts stay fresh in `auto` and `flow`: a checker answers from the
  stored verdicts only where it cannot run, and the result names it and
  says why. A checker that needs the network when nothing holds the network
  is such a one; the others run. In `open` they run as today.
- A `why` is required of a call exactly when the operator is asked. Today
  `run` decides that from its own reading of the grants.

### What an existing setup can notice

A refusal's words. The three points above. In `open`: the five gaps closed,
and a command under `never` contained instead of refused. Nothing in
`confirm`, `auto` or `flow` is held that was asked or refused before; the
table test below shows it cell by cell.

## Proof obligations

Proved before the code that uses it
([#1349](https://github.com/writfold-dev/writfold/issues/1349)).

### Kernel

`crates/writfold-core/src/native/authority.rs`, in the extractable style of
`approval.rs`. A sketch that type-checks is in
[2026-12-24-one-authority/sketch.rs](2026-12-24-one-authority/sketch.rs);
[laws.py](2026-12-24-one-authority/laws.py) beside it is the same kernel
in a form that runs here. It held every law below on 300 000 random lists,
and it agrees with today's `approval::standing` for every mode, five
classes and every word a file can say. That is a test and not a proof.

**Effect.** `Effect { act, at, name, call }`.

- `Act`: `Read`, `Write`, `Run`, `Reach`, `Fetch`, `Send`, `Commit`, `Push`,
  `Publish`, `Deliver`, `Report`, `Kb`, `Gate`, `Plan`, `Skill`, `Spawn`,
  `Mail`, `Ask`. `Send` is the project's content going to a model provider
  that is not the session's. `Reach` is a command's network; `Fetch` is one page read by
  the `web` tool. They are two acts because a file names them apart
  (`network`, `web`) and because a command can do the first and not the
  second.
- `At`, where the target lies, as the host classified it with every link
  followed and by whole path components:

  | `At` | Is |
  |---|---|
  | `Tree` | the work tree, a child's own tree, a work folder |
  | `Reserved` | `.git`, `.writfold/`, the KB, the Git directories of a linked worktree and of a work folder |
  | `Beyond` | a folder elsewhere, a tool root, an origin or a host, a branch the session made, a model on no list |
  | `Guarded` | a place that may hold a sign-in, the home folder and the root as wholes, no sandbox at all, a default or protected branch, a forced push |

- `name`: the target as interned numbers: path components, an origin,
  a command's leading words, a branch, a model. `call`: the call's number.
- `far(act, at)`, total and with no wildcard over the acts, so a new act
  does not compile until its rung is chosen:

  | Act | `Tree` | `Reserved` | `Beyond` | `Guarded` |
  |---|---|---|---|---|
  | `Read` | Within | Within | Beyond | Guarded |
  | `Write` | Change | Reserved | Beyond | Guarded |
  | `Run` | Within | Reserved | Beyond | Guarded |
  | `Commit` | Commit | Commit | Beyond | Guarded |
  | `Reach`, `Fetch`, `Send`, `Push`, `Publish`, `Deliver` | Beyond | Beyond | Beyond | Guarded |
  | `Report`, `Kb`, `Gate`, `Plan`, `Skill`, `Spawn`, `Mail`, `Ask` | Within | Within | Beyond | Guarded |

  `Far` is ordered `Within < Change < Commit < Beyond < Guarded < Reserved`.
  It is today's `approval::Class` with `Outside` and `Guarded` as one rung
  and `Reserved` above it.

**Statement.** `Said { word, by, scope }`, with private fields.

- `Word`: `No`, `Ask`, `Hold`.
- `By`: `Rule(id)`, `OwnFile`, `Project`, `Parent`, `Reserved`, `Mode(m)`,
  `Answer(request)`, `NoOperator`, `Nobody`.
- `Scope { act, lo, hi, name, call }`: one act or every act; a range of
  `Far`; a name that is `Any`, `Under(words)` (whole leading components,
  never empty) or `But(list)` (under none of these); and one call or every
  call.
- The constructors are the only makers:

  | Constructor | Makes |
  |---|---|
  | `own_file(word, scope)` | any word by `OwnFile`; a `Hold` is cut off above `Beyond` |
  | `project(word, scope)` | `No` or `Ask` by `Project`; nothing for `Hold` |
  | `rule(id, deny, call)` | `No` or `Ask` by `Rule(id)`, for that call |
  | `reserved()` | `No` by `Reserved` over the rung `Reserved` |
  | `mode(m)` | by `Mode(m)`: confirm holds up to `Within`, asks `Change..Commit` and asks before a write at `Beyond`; auto holds up to `Change`; flow up to `Commit`; open up to `Guarded` |
  | `answer(request, effect, wide)` | `Hold` by `Answer`, for the act and the rung of the effect that was asked about and no other. For this call: that call, and the effect's name with what lies under it. For the session: the first `n` components of the name, or any name; nothing at all for a `Guarded` effect |
  | `attenuate(lacks, askable, m)` | by `Parent`, for each act a child lacks. In `open`, or for an act not in `askable`: a `No`. Otherwise an `Ask`, and for an act a free run implies also a `No` on the free run itself |

**Decision.** `decide(said, effect, present, may_ask) -> Decided { word, by }`
with `word` Core's `Decision` (pass, ask, deny). Among the statements whose
scope covers the effect, the strongest wins, the first of equals:

| Strength | Statement |
|---|---|
| 4 | a `No`, whoever said it |
| 3 | a `Hold` by an answer, or by the mode `open` |
| 2 | an `Ask` |
| 1 | any other `Hold`: a file's, a mode's |
| | none covers: ask, by `Nobody` |

An ask becomes a deny by `Parent` where the agent may not ask, and by
`NoOperator` where nobody is present.

**A free run.** A run with no sandbox (`Run` at `Guarded`) is more than one
effect: the command can then do what the sandbox would have kept from it.
`implied` lists that as nine acts, each at every place but `Reserved`:

| Implied by a free run | At |
|---|---|
| `Read`, `Write`, `Reach`, `Commit`, `Push`, `Publish`, `Deliver`, `Gate`, `Plan` | `Tree`, `Beyond`, `Guarded` |

Every act is taken at every one of the three places, because a command
with no sandbox is not kept to the places a tool would name: it can commit
in a repository beyond the tree as well as in this one.

`bars(said, call)` is the first `No` whose scope covers one of them for an
unknown name: its act and its range of `Far` fit, and it is not restricted
to another call. For a free run `decide` treats that `No` as covering:
the word is deny by the one who said it, before any question, as for any
`No`. In `must` the call is refused; in `would` the free run is dropped and
the command runs in the sandbox, and the permit names who said no.

Not implied, each for a reason:

- `Fetch` and `Send`: they are the host's own acts, a page read by the `web`
  tool and a child's requests to its provider. A project's web list, or its
  no to a provider, must not put every command into the sandbox. A project
  that wants nothing to leave turns the network off as well.
- `Kb`, `Skill`, `Spawn`, `Mail`, `Ask`, `Report`: only the engine performs
  them; a command has no handle on them. `Gate` and `Plan` are implied
  because a free command can run `writfold kb gate run` and `writfold kb
  plan` through the command-line door, and the sandbox prevents that by
  keeping the reserved places read-only.
- The place `Reserved`: every session has `reserved()`, a `No` on that rung.
  It speaks of Writfold's own writers, `edit`, `create` and a contained
  command's binds. A free command is the operator's own shell: its `git`
  writes `.git`, which is what a free run is for, and the inventory reports
  what changed beside it (`uncontained_never_violates`). Were `Reserved`
  implied, no command would ever run free and `open` would mean nothing.
  `reserved_never_contains` states it, and a mutant that adds the place
  breaks it.

The same holds for a gate: its `would` is the same effect, so a gate goes
through the command-line door only where nothing bars a free run. Otherwise
it is contained as today, and one without declared outputs is refused with
both reasons.

Rank 2 lies between two strengths of `Hold` because both are needed:
`confirm` must out-ask a file's `held`, and `open` must out-hold a file's
`ask`. An answer outranks an ask because it is the operator's own word about
that scope.

**Permit.** `permit(said, must, would, present, may_ask)`. A call's `must`
effects are decided; the call's word is the least of them; every ask goes
into one box. A `would` effect is taken when it is already held and dropped
otherwise. It is never asked and never refuses the call. When a `No` dropped
it, the permit says so with who.

### Theorems

In `proofs/Calculus/Authority.lean`, linked from
`proofs/Writfold/Conform/Authority.lean`. A list is *made* when each member
comes from a constructor.

| Law | Statement | Mutants that must break it |
|---|---|---|
| `no_dominates` | A `No` that covers the effect gives deny, whatever else is in the list. | an answer above a `No`; `open` above a `No` |
| `open_refuses_only_by_no` | With `mode(open)` in the list and somebody to ask, the word is never ask, and a deny by `b` implies a `No` by `b` that covers the effect or, for a free run, bars it. | open's hold stops at `Beyond`; open's hold at strength 1 |
| `free_only_without_no` | A free run whose word is not deny has no `No` in the list that covers anything a free run implies. | `decide` does not consult `bars`; one implied act left out; `bars` consulted only when the word is pass (then `mode_monotone` breaks: `auto` asks where `open` refuses) |
| `reserved_never_contains`, `open_runs_free` | `reserved()` bars nothing. With `reserved()`, `mode(open)`, somebody present and no other `No`, a free run passes by `Mode(open)`. | `Reserved` among the implied places |
| `child_free_needs_all` | A child that lacks an implied act never runs free, in any mode, whether it may ask for the act or not, whatever was answered. | no `No` on the free run for an act that may be asked for |
| `attenuate_narrows`, `attenuate_trans` | For every effect a child's word is at most its parent's, at any depth. | one act skipped; the question said as a hold |
| `lacking_is_denied` | An act a child lacks is denied in `open`, and in every mode when it is not one the child may ask for. | `attenuate` ignores the mode; every lack counts as one that may be asked for |
| `lent_only_by_answer` | With `mode(m)` and `attenuate(.., m)` of the same mode: an act a child lacks passes only by an answer that covers the effect. No file and no mode gives it. | the question left unsaid; `attenuate` ignores the mode |
| `lent_is_asked` | Outside `open`, an act a child lacks and may ask for, about which no `No` and no answer speaks, is a question where somebody may be asked, and a deny where nobody may. | the lack said as a `No`, as it was |
| `confirm_asks_before_a_change` | In `confirm`, an effect on the rungs `Change..Commit`, or a write at `Beyond`, passes only by an answer. | no ask before a write at `Beyond` |
| `project_only_narrows` | Appending statements made by `project` never raises a word. | `project` returns a `Hold` |
| `only_operator_widens` | A member whose removal lowers a word is a `Hold` by `OwnFile`, `Answer` or `Mode`. | a `Hold` by `Project`; a `Hold` by `Parent` |
| `mode_monotone` | What a mode's statements pass, a looser mode's pass, over any list. | flow's hold stops at `Change` |
| `held_names_its_grant` | Pass by `b` implies a covering `Hold` by `b`; deny by `b` implies a `No` by `b` that covers the effect or bars a free run, or nobody to ask. | the last covering statement's `by` is returned |
| `guarded_needs_answer_or_open` | A `Guarded` effect passes only by `Mode(open)` or by an answer to a question about that effect in that call. | `own_file` does not cut off; a session answer is made for a `Guarded` effect |
| `answer_is_exact` | An answer covers what was asked. It covers an effect only of the same act and the same rung; an answer for one call also only in that call and under the name that was asked. | an answer covers every act of its call (a yes to a command's network then frees the command); an answer reaches the next rung (a yes to an origin then covers its redirect to a loopback address); an answer for one call matches any name (a yes to an origin then covers a redirect to another) |
| `would_never_asks` | A permit's word, its asks and its refusal do not depend on `would`. | a `would` that asks joins the box |
| `reserved_always_denied`, `no_operator_never_asks` | With `reserved()` in the list the rung `Reserved` is denied in every mode; with nobody present no word is ask. | |

`ceiling_holds`, `switch_needs_operator`, `open_needs_unlock`,
`resume_never_open` and the others of `Calculus.Mode` stay as they are: they
decide which mode a session is in, and `mode(m)` is called with that.

### Present laws as corollaries

Four bridge theorems state that on today's inputs the new kernel gives
today's answers, so that each present law follows and its kernel can go.

| Bridge | Says | Present laws that follow |
|---|---|---|
| `decide_is_standing`, `write_beyond_is_reach_and_change` | With `mode(m)` and a file's word as a statement, the word equals `approval::standing m class declared`, for every effect but a write at `Beyond`. That one is two classes, as the engine reads it today: the stricter of the file's word about the reach and the mode's word about a change nobody spoke of. (Mutant: confirm asks about every act at `Beyond`.) | `off_stays_off`, `ask_stays_ask`, `auto_is_standing`, `confirm_asks_commit`, `flow_holds_only_contained`, `network_needs_operator`, `outside_always_asks`, `protected_push_always_asks`, `open_holds_all_but_off`, `mode_monotone`, `project_never_widens`, `project_cannot_hold`, `project_word_only_narrows` |
| `permit_is_need` | With the site's decision as a `rule` statement, the permit's word equals `approval::need`, except a rule's ask in `open` (question 1). | `rule_deny_stays`, `need_pass_iff`, `no_operator_never_asks`, `approval_never_lifts_deny`, `pass_needs_answer` |
| `attenuate_is_within` | With `attenuate` of the acts the grants do not allow, none of which may be asked for, the word is deny exactly where `grants::within` denies. | `meet_exact`, `grants_narrow`, `never_more_than_asked`, `narrow_trans`, `call_within_grants`, `child_cover_narrows`, `child_mode_at_most_parent` |
| `listed_is_allowed` | With a `Hold` per origin the operator lists and a project's list as a `No` on all but its origins: pass exactly when `web::allowed`; deny exactly when the project leaves the origin out; otherwise ask. | `allowed_iff`, `allowed_never_widens`, `project_only_narrows` of `Calculus.Web` |
| `send_is_goes` | With a `Hold` per provider allowed for the project, for a provider that is not the session's and in a mode that does not hold `Beyond`: pass, ask and deny exactly as `provider::goes` sends, asks and refuses. | `allowed_goes`, `outside_asks_or_refuses` of `Calculus.Provider` |

`no_operator_no_web` is no longer true, on purpose.
`outside_never_covered`, `session_clears_no_write_or_outside` and
`secret_never_covered` follow from `guarded_needs_answer_or_open`.

### Tested and unproved

- The classifier of places: links, a linked worktree's Git directories, a
  work folder, the sign-in list. Unit tests with real links.
- Each tool's `effects()`: the table test below, one row per kind of call.
- The reading of the two files into statements.
- That a tool does only what its permit lists: containment for a command,
  and for the file tools an open that takes the permit (see "What could go
  wrong").

### Referent, universe, site

- **Referent.** `by` in a refusal, a box and the journal is the statement
  that decided, by `held_names_its_grant`. The words for it come from one
  table, `remedy(by, word, effect)`.
- **Universe.** The statements in force for the agent at the moment the call
  is judged; the effects the tool declared for that call. A target the host
  cannot read is classified as far as it could be, so no effect is left
  unjudged.
- **Site.** Pre-tool, and the publish, deliver, mail, skill and spawn sites,
  through the same `permit`. The root offers and a tool's later effects call
  `decide` on the permit's frozen list.

## Design

### The maker

`Engine::authority(agent)` is the one place that builds the list, in this
order: `reserved()`; the site's verdict as `rule(..)`; the project's file;
the operator's file; the answers in force; `mode(m)`; for a child, its
parent's list and then `attenuate(lacks, askable, m)` with the `No` of a
tree it may not write. `m` is the mode that `mode(m)` was made with: the
maker reads it once for both, because the laws about a child are over that
pair. Given another mode, `open`'s hold would pass a child's question.

A lifetime is not a field. An answer for one call is removed when it is
spent, a session answer when the operator revokes it, a mode's statements
when the mode is switched. A statement that has ended is not in the list.

What the operator configured is `Hold` statements: `held` words,
`[web] allow`, work folders, shown folders, accepted tool roots,
`[model] children`. What is not configured is no statement, and the mode
answers: ask in `confirm`, `auto` and `flow`, held in `open`.

### A tool

```rust
pub trait Tool: Sync {
    fn name(&self) -> &'static str;
    /// Every effect this call would have. There is no default.
    fn effects(&self, call: &Call, places: &dyn Places) -> Result<Wants, String>;
    fn run(&self, call: &Call, permit: &Permit, progress: &mut dyn FnMut(&str)) -> Outcome;
    fn cancel(&self, _call: &Call) {}
}
pub struct Wants { pub must: Vec<Effect>, pub would: Vec<Effect> }
```

The host calls `effects()` once, when the model's call arrives, and the
effects are journaled with the call. `Permit` exists
(`H/engine/agents.rs`, "the authority to run one call", not `Clone`, made
only by `Engine::dispatch`). It gains what was decided: the held effects
with their `by`, the dropped ones, and a frozen copy of the list with
`may(effect)` for effects that are known only while the call runs.

| Tool | `must` | `would` |
|---|---|---|
| `run` | `Run` at `Tree` with the command's words; `Write` at `Tree` with `write`; `Reach` with `network`; `Read` or `Write` at each named folder's place; `Commit` or `Push` when the command holds one; `Run` at `Guarded` with `"outside": true` | `Run` at `Guarded` |
| `web` | `Fetch` at the origin | |
| `kb` | `Kb` for a reading verb; `Gate`, and `Reach` when the gate declares the network, for `gate run`; `Plan` for `plan` and `checkpoint` | `Run` at `Guarded` for `gate run`; for `stale` and `check`, per installed checker, `Run` at `Guarded`, `Run` at `Tree` and its `Reach` |
| `edit`, `create` | `Write` at the path's place | |
| `read`, `search` | `Read` at the path's place | |
| `spawn` | `Spawn`, at `Beyond` with the model's name when it is on no list; `Send` with the provider's name when it is not the session's | |
| `commit`, `deliver`, `publish`, `report`, `skill`, `mail`, `ask` | one effect of that act | |

**No sandbox without a flag.** Only `Mode(open)` or an answer for that very
call ever holds a `Guarded` effect. So in three modes `run`'s `would` is
dropped and nothing changes, and in `open` a command runs free unless a
`No` bars it. A child without write or network has a `No` from `attenuate`
on an implied act, or on the free run itself where the act is one it may
ask for, and stays contained (`child_free_needs_all`). The merged
`open && held.write && held.network` is that corollary, and so is the
contained run of a session whose file turns the network off, which the
merged `open` lacks
([#1371](https://github.com/writfold-dev/writfold/issues/1371)).

**A verb that starts a program.** `kb stale` and `kb check` are reading
verbs that start the operator's `writfold-check-*` programs. Their `must`
is `Kb`, which the stored verdicts can always answer. Each checker is a
`would` of its own, in three forms, and the tool takes the widest its
permit holds:

| Form | `would` | Held |
|---|---|---|
| free, as today | `Run` at `Guarded` | in `open`, where nothing bars a free run |
| in the sandbox | `Run` at `Tree` with the checker's name, and `Reach` with it when the checker declares the network | the run always; the network by a file's `held`, by the session's answer in `flow`, or by a `network:` scope |
| from the store | nothing | always |

A checker that declares the network and gets none answers from the store
alone and is named: `writfold-check-links: from the stored verdict of 23
December, it needs the network and nothing holds it`. The others run. Where
containment is not available, every checker answers from the store and the
line says that. No uncontained program is started outside `open`, a turn
that only reads included, and no rule says so: it is what `would` means.

The change of these two verbs and the contained checkers land together
([#1280](https://github.com/writfold-dev/writfold/issues/1280), before the
fourth pull request of the wiring). Until then the verbs start their
checkers as today, and the table test shows that as it is. `auto` and
`flow` lose fresh verdicts in no release.

**What a box offers** is one table, `offers(effect)`, beside `remedy`: a
`Guarded` effect offers this call only; a sign-in place and a `Send` start
on No; a `Send` offers the session and a tick for this project. No tool and
no box decides it for itself.

**The five gaps** close by classification: an unlisted origin, an unlisted
model, a path beyond the tree and a tool root are `Beyond` effects that
nobody spoke about; a gate's free run is a `would`. The root offers ask the
list whether a free run or a read of that root is held, and raise no box
when it is.

### Before and after

| Decision | Before | After |
|---|---|---|
| What a call reaches for | `standings::reaches`, by substring | the tool's `effects()`, journaled |
| A rule's deny | the site's verdict, joined in `approval::need` | a `No` by `Rule` |
| The agent holds it | `grants::within` | `attenuate`'s `No` by `Parent` |
| A file's `held`, `ask`, `off` | `approval::standing`, `worded`, `effective` | `Hold`, `Ask`, `No` by `OwnFile` or `Project` |
| `[outside] never` | `forbidden_outside` in `needed`, with the mode | a `No` by `Project` on a free run under those words |
| A web origin | `web::allowed`; `web_refusal`; `Web.allow`; fetch's list | a `Hold` per listed origin, a project's `No` on the rest; redirects ask the permit |
| An earlier answer | three lists and four `covers` | a `Hold` by `Answer` with a scope |
| The mode | `standing`'s first argument; `Held.open`; `Rights.open`; `unsandboxed` | `mode(m)`: two statements at most |
| How a command starts | `Run::admitted` from `given`, `approvals`, `cleared` | the permit's held effects, then `run::admit` |
| How a gate's command starts | `gate_plan`, `network_approved` | the permit's held effects |
| A path beyond the tree | each file tool | the classifier, then `decide` |
| The reserved places | each file tool; `run::violates` | `reserved()`; `violates` stays for what a command changed |
| A child's model | `model.rs`, `engine/children.rs` | a `Hold` per listed model |
| A child on another provider | `provider::goes`, a second decider at `spawn` | a `Hold` per provider allowed for the project, on the effect `Send` |
| The checkers of `kb stale` and `kb check` | nowhere: started with no sandbox in every mode | a `would` per checker: free, in the sandbox, or from the store |
| What a box offers and where it starts | each box | `offers(effect)`, one table |
| The root boxes | each offer | `decide` on the list |
| Who said so | a sentence written at each site | `by`, and one table |

### What goes

- **Types:** `standings::Reach`, `approval::Class`, `approval::Standing`,
  `approval::Reach`, `tool::Rights`, `Call.kind`, `Call.net`, `Call.shows`;
  later `run::Reach`, `run::Approved`, `grants::Effect`, `grants::Grants`.
- **Functions in Core:** `approval::{standing, unsaid, worded, effective,
  project_ok, decision, need}`, `web::allowed`, `provider::goes`; later
  `approval::{covers, covers_folders, covers_hosts, declared, session_rungs,
  child_rungs}`, `web::covers`, `run::gate_plan`, `grants::{allows, meet,
  child, askable_child, request_within, within, effect_of}`.
- **In the harness:** `standings::{reaches, flag, listed, writes,
  above_standing}`, `Standings::{declared, word, web_allowed,
  forbidden_outside}`, `Engine::{needed, stood, web_refusal, judged_in,
  rights_at, held_for, held_reach, shell_covered}`, `Tool::{kind, rights,
  approve}`, `Permit.cleared`, `Held.open`.
- **In the agent:** `Run.given`, `Run.approvals`, `unsandboxed`,
  `Kb.given`, `Kb.approvals`, `network_approved`, `Web.allow`, the tree
  bounds of four file tools, the conditions of three root offers, the
  sentences of `tools/run/barred.rs`.
- **Keys of the harness file**, in step (e): `[effects]` with its words,
  `[web] allow`, `[outside] never` and `[model] children` become four tables
  with one grammar of scopes, `kind` or `kind:target`:

  ```toml
  [hold]   # the operator's own file only
  scopes = ["network", "web:https://docs.rs", "read:~/reference", "model:kimi/k2"]
  [ask]
  scopes = ["publish"]
  [never]
  scopes = ["deliver", "outside:git push"]
  [only]   # of this kind, nothing but these
  scopes = ["web:https://docs.rs"]
  ```

  A project's file may have `[ask]`, `[never]` and `[only]`. A `[hold]` in
  it refuses the session start, as `held` does today.

  The grammar has to carry what other issues would otherwise add as keys of
  their own, so it has these from the start:

  | Wanted by | Written as | Is |
  |---|---|---|
  | Folders kept for sessions started in one tree ([#1314](https://github.com/writfold-dev/writfold/issues/1314), its `[[kept]]`) | `[[hold]]` with `in = "~/work/site"` beside `scopes` | the table's statements are in the list only for a session started in that tree. Any of the four tables may be repeated with an `in` |
  | A provider allowed for one project ([#1125](https://github.com/writfold-dev/writfold/issues/1125)) | `send:kimi` in such a table | a `Hold` on `Send` under that provider |
  | Commands that pass with the network ([#983](https://github.com/writfold-dev/writfold/issues/983), its `[run] pass`) | `network:gh issue list` | a `Hold` on `Reach` for one plain command that begins with these words |
  | A host under the network ([#982](https://github.com/writfold-dev/writfold/issues/982)) | `host:crates.io` | a `Hold` on `Reach` whose name is that host, asked of the permit per connection once the proxy runs |
  | `outside:git push` | as written | matched as step (g) matches a `never`: against every invocation the command reader finds |

  A name the host cannot read, such as a command the reader cannot follow,
  lies under every `No` and `Ask` of its act and rung and under no `Hold`
  with a name (`unknown_name_narrows`, in step (g); it is `might` used for
  an effect as `bars` uses it for a free run).

### What could go wrong

- **An effect is forgotten.** A tool cannot leave `effects()` out. It can
  leave one effect out. Three checks: a contained command cannot do what its
  permit lacks, because its binds are made from the permit; the file tools
  open a path through the classifier with the permit, and get no handle for
  a place that is not held; and the table test has a row for every tool the
  registry lists and fails for one that has none. A free command can do
  anything, which is what `open` says on the screen.
- **An effect is misclassified.** `far` has no wildcard. The classifier is
  one function with tests on links. What it cannot read counts as the
  farthest it could be, so an error costs a question and never grants.
  `[outside] never` matches leading words today, so `sh -c "git push"`
  passes it; step (g) matches it against every invocation Core's command
  reader finds and counts a command it cannot follow as covered. With the
  fall-back to the sandbox that costs containment and no work.
- **Time of check against time of use.** A call that has not started is
  judged again in the mode it starts in, and only a pass starts; a call
  that is running keeps its permit. A call that would now need an answer
  ends and says to ask again, until the turn kernel can go back to asking. The classifier's resolved path
  is in the permit and the tool acts on that; "a folder that leads
  elsewhere than judged" stays a refusal. An answer is bound to the call's
  digest, as now.
- **Answers under a changed mode.** An answer is a statement of its own and
  outranks an ask, so it survives a switch in both directions; a switch adds
  and removes only the mode's statements. `/mode` shows `held by your
  answer 3` and `/approvals` revokes it. Nothing is answered in `open`, so
  leaving `open` leaves no answer behind.
- **Resume and replay.** A replay reads the journaled effects and words and
  never classifies or decides again. A resume builds the list anew: the
  files as they are now, the answers a resume keeps today, and the mode by
  `mode::resume`, which never yields `open`. A journal written before step
  (a2) has no effects: its conversation is read and none of its unfinished
  calls runs.
- **A lent right that outlives its call.** The kernel says that only an
  answer passes what a child lacks, and an answer for one call covers that
  call alone (`answer_is_exact`). It does not say that the answer must be
  one for a single call: a session answer answers a child's question as it
  answers any. So the maker gives no session answer for an act the calling
  agent lacks, the box for such a call has no session form, and a test
  holds both. Closing it in the kernel means an answer's strength by its
  call, which is step (d).
- **A `would` that smuggles.** By `would_never_asks` and
  `guarded_needs_answer_or_open` a `would` gets only what a standing
  statement already holds.
- **A free run that does what a file turned off.** The table test showed it
  in the merged `open`: with the network, changes or folders `off`, a plain
  command was held free and did all of it
  ([#1371](https://github.com/writfold-dev/writfold/issues/1371)). A `No`
  on one effect said nothing about the free run that implies it.
  `free_only_without_no` closes it for `open` and for an answered
  `"outside": true` alike. A `No` with a name, such as a folder never to be
  read, bars every free run too: only the sandbox keeps a command out of a
  folder.
- **Cost.** One call costs statements times effects scope checks, each a
  comparison of a few numbers; no file is read and nothing is parsed. The
  list is the fixed three, the lines of two files, the answers in force, one
  rule and at most seventeen of a child: tens. A call has two effects and
  one per named folder. Today `standings::reaches` runs at five sites per
  call and reads the command again at each. Measured in the first pull
  request of (a2): the engine's time to replay a journal of 1 000 calls
  (`crates/writfold-harness/src/replay.rs`) before and after, stated in the
  pull request, with a unit test that `effects()` runs once per call.

## Compatibility and reversibility

No compatibility is kept. The journal's call lines change in (a2), the
harness file in (e); each release says so. Until (a2) is merged the kernel
is unwired and can be removed without a trace. After it, reverting means
restoring the deleted deciders, so (a2) lands as four pull requests and the
table test is the same file before and after.

## Alternatives

- **Patch each of the five places with the mode.** It is the present
  shape, plus five conditions, and the sixth place is found by the owner.
- **A layer above the present deciders** that consults them. Rejected: two
  answers to one question, and the vocabularies stay.
- **Scopes only, as an access token has**, with no `Ask` and no order of
  strength. It cannot say `confirm`, and a file's `ask` would have to be a
  missing grant, which `open` could not tell from silence.
- **Four outcomes, with "undecided".** Not needed: a target that cannot be
  read is classified as far as it could be, which decides it.
- **A model that answers for the operator.** Rejected in the modes RFC, and
  again: the decision stays a proved function.
- **Refuse a command under `never` in `open`**, as the merged `open` does.
  Rejected in review: it stops work that the sandbox can do.
- **A waiver**, a grant that lifts one rule's deny. It fits as a `Hold`
  scoped to that rule above that rule's `No`. Not in these steps.

## Evidence and tests

- **The table**, before anything is wired
  ([#1348](https://github.com/writfold-dev/writfold/issues/1348)):
  `crates/writfold-harness/tests/authority_table.rs` prints, from the
  present code, every tool's kinds of call against the four modes and seven
  conditions (nothing said, the operator's file `held`, `ask`, `off`, the
  project's no, a child without the right, no operator). The golden file's
  diff is the review of each pull request of (a2). Before (a2) it gains, on
  the rows of `run` and `gate run`: another effect turned off (the network,
  changes, folders, publishing), a child that holds every right, a child
  without write, a child without the network, and what the call runs as
  after the operator's yes; and on every row a rule that denies and a rule
  that asks.
- **The session of the audit**, scripted: in `open`, with no `[web]`, no
  `[model] children`, an undeclared gate, an edit and a read beyond the
  tree and no accepted root, there is no box and no refusal; with a
  project's `never`, `off` and web list, each refuses or contains and names
  the project.
- `grep -rn "Mode::Open" apps crates/writfold-harness/src` finds the mode's
  own module, the view and the journal's codec, and no tool.
- Gates: quality, unit, proofs with the mutants above.

## Rollout

Each step leaves a working product. Sizes: S up to a day, M two or three, L
a week.

| Step | What | Size | Issue |
|---|---|---|---|
| a0 | The table test, from the present code | S | [#1348](https://github.com/writfold-dev/writfold/issues/1348) |
| a1 | The kernel, proved, unwired, with its bridges | M | [#1349](https://github.com/writfold-dev/writfold/issues/1349) |
| a2 | The permit reaches every tool; `open`'s gaps close. Four pull requests: the trait and the permit with today's answers; web, models and providers; the file tools; gates, checkers and root boxes | L | [#1350](https://github.com/writfold-dev/writfold/issues/1350) |
| b | Session answers by words, folders, hosts and origins become scopes of one `answer` | M | [#1351](https://github.com/writfold-dev/writfold/issues/1351) |
| c | One proved function from a permit to a command's binds: `run::admit`, `Approved`, `gate_plan` | M | [#1352](https://github.com/writfold-dev/writfold/issues/1352) |
| d | Grants become `attenuate`: `grants::Grants`, `askable` by act, `may_ask`; only an answer to that very call lends a right | M | [#1353](https://github.com/writfold-dev/writfold/issues/1353) |
| e | The harness file: `[hold]`, `[ask]`, `[never]`, `[only]`; `/mode` reads the statements | M | [#1354](https://github.com/writfold-dev/writfold/issues/1354) |
| g | Honest classification: `never` through the command reader; loopback, link-local and private addresses are `Guarded` | S | [#1355](https://github.com/writfold-dev/writfold/issues/1355) |

By release, as planned on 24 December 2026:

| Release | Holds | Proof run |
|---|---|---|
| v0.6.0-dev.91.2 | a0, a1, and the first two pull requests of a2. A free run barred by a `No` ([#1371](https://github.com/writfold-dev/writfold/issues/1371)) is a must of it | yes |
| v0.6.0-dev.91.3 | the third and fourth pull requests of a2, with [#1280](https://github.com/writfold-dev/writfold/issues/1280) before the fourth; g | yes |
| v0.6.0-dev.92 | nothing of this RFC | |
| v0.6.0-dev.92.1 | b, c and d, in one proof run | yes |
| v0.6.0-dev.92.2 | e, then [#1314](https://github.com/writfold-dev/writfold/issues/1314) in its grammar | no kernel changes |

The hooks of other hosts call the same `decide` once a statement can be
made from their policy; that is not planned here.

## Unresolved questions

None blocks. Defaults taken, for the owner to change:

1. **A rule that says `ask`, in `open`: held.** Today it still raises a box
   there, because `approval::need` joins the site's word after the mode. By
   the same reason that holds a file's `ask`, it is "somebody said ask", not
   a no. Consequence: a project whose policy asks before something is not
   asked in `open`; a project that must stop it says deny. To keep today's
   behaviour, a rule's `Ask` gets strength 3.5; one line.
2. **The operator's own `ask`, in `open`: held**, as decided. Claude Code
   does the other: an explicit ask rule still prompts in its bypass mode.
   Consequence here: an operator who wants one thing asked even in `open`
   has no word for it; they have `flow`, and `off`. If wanted, an `Ask` by
   `OwnFile` gets strength 3.5 and `open_refuses_only_by_no` gains "or the
   operator's own ask".
3. **Outside `open`, the file tools and an unlisted model ask** where they
   refuse today. It follows from the vocabulary. The other choice is a
   `No` by Writfold on those effects outside `open`, which is a mode read
   by name, and is not proposed.
4. **Journals written before (a2)** are read for their conversation only.
5. **`publish`, `deliver` or `commit` turned off puts every command of
   `open` into the sandbox**, as the network, changes and folders do. A
   free command has the operator's sign-ins and can post or commit by
   itself; in the sandbox it has none. The other choice is to leave those
   three out of what a free run implies, and then `open` posts what a file
   turned off.

## Decision log

- 2026-12-24: drafted at the owner's request that `open` be open by
  structure and not by conditions. The first idea was an access token with
  scopes; reading the code showed the missing piece to be the difference
  between silence and a no, and an order of strength in which a file's
  `ask` lies between a mode's hold and `open`'s. The shape was checked with
  a sketch against nine laws before the text was written. The coordinator's
  review settled three points: a command under `never` runs contained in
  `open` and says so; the table test comes first; (a2) lands as four pull
  requests. Accepted under the owner's accept-by-default rule; the owner
  reviews, amends or rejects afterwards.
- 2026-12-24: before the kernel is proved, an error of the first statement
  was found and removed. An answer for one call covered every effect of
  that act in the call on any rung, and a rule's scope was a name. So a yes
  to one origin covered that call's redirect to another origin or to a
  loopback address. A scope now has a call of its own beside its name, and
  an answer is for the act, the rung and the name that were asked
  (`answer_is_exact`). The coordinator's review of the grooming added one
  condition: `auto` and `flow` lose fresh verdicts in no release, so the
  contained checkers are the second `would` of `kb stale` and `kb check`
  and land with the change, and a checker answers from the store only
  where it cannot run.
- 2026-12-24: grooming of the open issues against this RFC brought four
  points. A child on another provider is its own effect, `Send`, and
  `provider::goes` becomes statements with a bridge; the RFC had folded
  [#1125](https://github.com/writfold-dev/writfold/issues/1125) into the
  question about a model, which is a different question. A model may raise
  a box for a sign-in folder; that box starts on No and offers this call
  only. `kb stale` and `kb check` start programs, so the checkers are a
  `would` free run. The grammar of step (e) carries a tree, a command's
  words and a host from the start. The releases are in "Rollout".
- 2026-12-24: the table test, printed from the merged `open`, showed that a
  plain command there does what a file turns `off`
  ([#1371](https://github.com/writfold-dev/writfold/issues/1371)). Added:
  what a free run implies, `bars`, and the laws `free_only_without_no`,
  `reserved_never_contains` and `child_free_needs_all`; `attenuate` lost
  its special `No` on a free run, which now follows. The first form
  consulted `bars` only for a held free run, and the law runner refused it:
  `auto` then asked where `open` refused. `Fetch` became an act of its own
  beside `Reach`, so that a project's web list does not contain a command.

- 2026-12-24: the review of the wiring showed two things the first
  statement had wrong or left out. `mode(confirm)` asked on the rungs
  `Change..Commit` only, so a file that holds folders passed a write beyond
  the tree in `confirm` with no question; the mode now asks before that
  write, and the bridge to `standing` names it as the one effect that is
  two classes. And a child's missing right was a `No` in every mode, where
  the release before asked the operator about that exact call
  ([#1202](https://github.com/writfold-dev/writfold/issues/1202)). The
  coordinator decided, from the owner's stated preference, that outside
  `open` it is a question for that one call, that `open` lends nothing, and
  that a file's no still wins. `attenuate` takes the acts a child may ask
  for and the mode, and says a question where it said a no; `decide` and
  the order of strength are unchanged. Checked in the law runner with eight
  mutants. Left for step (d): which acts a child may ask for, by act; and a
  kernel in which a session answer cannot lend.

## Amendment: one session scope for a run past the sandbox (26 December 2026)

Ruled on [#1351](https://github.com/writfold-dev/writfold/issues/1351).

**What changes.** A session yes by a command's leading words for a run with no
sandbox goes: it covered commands nobody had seen. In its place a box for such
a run may offer one session scope, this exact command: the same words, the
same folder, the same reach and the same folders shown, nothing wider. Every
other guarded effect (a push to a default or protected branch, a merge, a
publish, a folder that may hold a sign-in) has no session scope. One is as it was: an
address written as itself that reaches this machine or a private network
([#1355](https://github.com/writfold-dev/writfold/issues/1355)) keeps its yes
for the session.

**How it is said.** No statement stands for the session. The engine keeps the
run that was shown, and `authority::again` compares a later one with it in
every part. Only when they are equal does it give a statement, and that is an
ordinary answer for the later call. So `guarded_needs_answer_or_open` reads as
before, and "the answer to that very call" now means an answer that names the
call: given at its box, or given at an earlier box for the equal run.

**Laws.** `again_is_exact`: `again` says something only for a run past the
sandbox equal to the one shown, and what it says is the answer for that call.
`again_made`, `sameRun_iff`. Mutants: a cover by leading words, a cover of
another folder, of another act, of other folders shown.

**The other covers,** now read from `authority::covers`: `cover_is_prefix`
(what a statement under words covers begins with them, and no words cover
nothing), `compound_never_covered`, `session_never_guarded`.

`/approvals` lists such a yes like any other and revokes it.

**What "equal" does not cover.** The yes is to the command line, not to the
files it runs: the same line after a script or a build file changed is the
same run. A run past the sandbox, guarded acts included, may then pass with no
box at that call. What the box, the guide and this amendment promise is the
line, the folder, the network and the folders shown.

"The folder" in the kernel is the agent the call is of. That is sound only
while an agent's folder cannot change within a session, which is an invariant:
a command takes no folder to start in, and an agent's own tree is made once
and never moved. A test breaks if either changes.

**Equal means equal.** The kernel compares numbers. Each session keeps a table
that gives every word a number of its own, so two numbers are equal exactly
when the words are, for commands, leading words, folders, origins and bind
paths alike. A resume fills the table again from the journal's words.

**The whole act** is an answer of its own, `authority::answer_whole`. A width
with no word gives no answer (`empty_covers_nothing`). What `again` returns is
the statement the decision reads, and it names the approval that said yes; the
result of that run begins with it.

## Sources

1. Birgisson and others, "Macaroons: Cookies with Contextual Caveats for
   Decentralized Authorization in the Cloud", NDSS 2014:
   <https://research.google/pubs/macaroons-cookies-with-contextual-caveats-for-decentralized-authorization-in-the-cloud/>
2. Biscuit, specification: <https://doc.biscuitsec.org/reference/specifications.html>
3. Cedar, authorization: <https://docs.cedarpolicy.com/auth/authorization.html>
4. Zanzibar: <https://research.google/pubs/zanzibar-googles-consistent-global-authorization-system/>
5. OAuth 2.0, access token scope: <https://datatracker.ietf.org/doc/html/rfc6749#section-3.3>
6. Claude Code, permission modes: <https://code.claude.com/docs/en/permission-modes>
7. Claude Code, permissions: <https://code.claude.com/docs/en/permissions>
8. Codex, approvals and security: <https://learn.chatgpt.com/docs/agent-approvals-security>
