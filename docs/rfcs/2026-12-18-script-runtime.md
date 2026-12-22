---
rfc: "2026-12-18-script-runtime"
title: "If scripts return: one small guest, behind the same sites"
status: draft
implementation: not-started
authors: [Fable]
created: 2026-12-18
updated: 2026-12-18
issue: "https://github.com/writfold-dev/writfold/issues/459"
milestone: "Harness: backlog"
supersedes: []
superseded_by: []
blocked_on:
  - "owner question: is Code Mode un-parked, and on which measured need?"
  - "https://github.com/writfold-dev/writfold/issues/456"
  - "https://github.com/writfold-dev/writfold/issues/470"
---

# RFC: If scripts return: one small guest, behind the same sites

Code Mode is parked ([deferral](2026-12-16-code-mode.md), #459). The owner
asked for thoughts in the meantime: what the literature supports, which
runtime and language to ship if it returns, and what would justify it. This
is a draft. It authorises nothing and changes no grant. The deferral stands
and its survey of where programs run is not repeated here.

## Proof obligations

None now. If built, the obligations are the
[direction RFC's](2026-12-18-harness-direction.md#proof-obligations) and two
more, stated here so the design is judged against them:

- `script_call_is_call` (Lean): a host call made by a script enters
  `turn::step` as an ordinary `Wants`, so `dispatch_needs_pass` and
  `release_needs_record` hold for it with no new theorem.
- `derived_never_witnesses` (Lean): text a script returns is a derived
  value. It cannot meet a `saw:` requirement for the bytes it was computed
  from, and the gaps of its inputs are the union carried on its result.

## What the literature supports

Sources read 2026-12-18. Vendor posts are designs and single examples, not
measurements of Writfold.

| Source | What it shows | What it does not |
|---|---|---|
| [CodeAct](https://arxiv.org/abs/2402.01030) (Wang et al., 2024) | Letting a model act by writing Python, compared with JSON or text actions: the abstract reports up to 20% higher success rate on its benchmarks | Token cost on a coding harness with three tools |
| [Cloudflare Code Mode](https://blog.cloudflare.com/code-mode/) | A typed API and TypeScript in V8 isolates; the claim that models write code against an API better than they call tools directly | A local, offline runtime; a crash protocol |
| [Anthropic, code execution with MCP](https://www.anthropic.com/engineering/code-execution-with-mcp) | One illustrative workflow falling from 150,000 to 2,000 tokens by loading tools on demand and filtering in code | A forecast for a small, fixed tool set |
| [Anthropic, advanced tool use](https://www.anthropic.com/engineering/advanced-tool-use) | Programmatic tool calling in a code-execution sandbox; a reported average fall from 43,588 to 27,297 tokens on complex research tasks | Local admission of each nested call |
| [smolagents](https://huggingface.co/docs/smolagents/tutorials/secure_code_execution) | An AST interpreter for a Python subset, and the plain statement that no local Python sandbox can be completely secure; real isolation is a remote or container sandbox | A boundary to rely on |
| [Six Pitfalls in Measuring the Cost of Coding Agents](https://arxiv.org/abs/2612.15434) (abstract only) | Code mode was cheaper on one suite, a replication failed, and cache accounting flipped the sign for half the models | That code mode is never cheaper |

Reading them together: scripts help when a task is a **mechanical chain**,
many calls whose intermediate results the model does not need to read
(filter 400 rows to 5, join two listings, repeat a check over a set). They
do not help, and can cost more, for a single lookup or for work where each
result changes the next decision. The savings quoted come mostly from large
tool catalogues and large intermediate results, neither of which a harness
with six tools and bounded reads has by default. And the measurement is
fragile: prompt caching can reverse it.

## Recommendation

If it returns, ship **one** guest:

- **Language: a Python subset.** It is what models write most reliably for
  small data work, and what the literature measured. Not a new DSL.
- **Runtime: [Pydantic Monty](https://github.com/pydantic/monty), the core
  crate, start and resume.** It is Rust, has no CPython and no OS interface
  by default, and suspends at a host call so the host can decide and resume.
  That suspension is exactly a `Call` arriving at a site.
- **Placement: a disposable child process of the same binary**, re-executed
  as a worker, one per script, under the same Landlock and seccomp profile
  as `run` with nothing granted. Not in the engine's process: a guest abort
  must not take the journal with it. Not the Monty pool, which brings an
  async runtime and gRPC for a local pipe.
- **The interpreter is not the boundary.** Monty's own
  [postmortem](https://pydantic.dev/articles/hack-monty-postmortem.md)
  records a sandbox escape found within two days of inviting attack. Treat
  language isolation as depth; the process confinement is the wall.
- **Read-only first.** A script may call `read`, `search` and read-only `kb`
  verbs. No `edit`, `run`, `spawn`, `mail`, `deliver` or gates from a script.
- **No libraries.** No site-packages, no imports beyond what the guest
  ships. A task that needs pandas is a `run` of an approved interpreter,
  with one recorded attempt and no nested witnesses.

Fallbacks, in order, if Monty's subset proves too small in the measured
cases: **QuickJS through `rquickjs`** (plain JavaScript; memory limit,
interrupt handler and stack limit are in its API), then **Starlark** if
determinism matters more than familiarity. Not V8 or Deno (a large native
build for a static musl binary), not Wasm first (it needs a guest language
anyway), not Lua or Rhai (models write them worse), and system Python or
Node only under `run`.

## How it meets the sites

A script is one `Call` of a new kind, `script`, judged at `pre-tool`. Each host call it makes suspends the guest and enters the
engine as another `Call` from the same agent, with the script as its
parent: judged at `pre-tool`, recorded at `post-tool`, and resumed with the
recorded outcome or a refusal the script can read. The script's final value
is released to the model with a trailer listing every nested record and the
union of their gaps. A script cannot produce a witness: if it fetched 400
lines and returned two, two are what the model saw.

This costs nothing new in the kernel, which is the argument for building
the direct path first: if the sites are right, a script is only a caller.

## Un-parking

Not a benchmark pilot. The journal (#470) already holds what is needed:

1. **Measure real sessions.** Count *mechanical chains*: runs of three or
   more calls by one agent with no model text between them, where each
   result's bytes were more than ten times what the next request quoted.
   Report how many turns and input tokens they account for.
2. **Un-park when** such chains account for at least 20% of input tokens
   over two weeks of the owner's own use, and two concrete tasks are named.
3. **Then** the deferral's thresholds apply to the trial itself: at least
   one median model turn saved per task, at least 20% off median billed cost
   or end-to-end time, neither made worse, with cache conditions fixed and
   published.

A safety or evidence failure ends the trial regardless of savings.

## Open for the owner

- Is "Python subset, no libraries" acceptable, or is the wish closer to
  "agents can use a real scripting environment"? The second is `run` with a
  pinned interpreter, and is a different feature.
- Would scripts ever write? This draft says no.

## Decision log

- 2026-12-18: Drafted at the owner's request for thoughts while Code Mode is
  parked. Not accepted; nothing may be built on it.
