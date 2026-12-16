---
rfc: "2026-12-16-grounding-in-existing-harnesses"
title: "Try grounded review in Claude Code and Codex CLI before a native harness"
status: accepted
implementation: not-started
authors:
  - codex
created: 2026-12-16
updated: 2026-12-16
issue: "https://github.com/writfold-dev/writfold/issues/445"
milestone: "Later"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: Try grounded review in Claude Code and Codex CLI before a native harness

## Proof obligations

No Writfold decision changes. This exercise uses the existing
[agent protocol](../guide/agents.md) and the
[review recipe](2026-12-16-claim-evidence-review.md). The parent
owns the work. A host carries a prepared question and returns a proposed
review. Neither host may mark an author's assertion true, mark a plan
step complete or attest for a person.

Keep [`spec/Invocation.tla`](../../spec/Invocation.tla) as the reference
for existing prepare and delivery behaviour. The exercise grants no new
write capability or automatic recovery. Test adapter IO, loss, replay and
cancellation with stand-ins. If a native runner later persists dispatch
or imports a delayed completion, model that protocol separately before
implementation. Include the crash after dispatch, duplicate completion,
revocation and a parent moving to another step. Require one owner of
progress and no credit from a late response. The companion RFC sets the
proof boundary for any future structural decision.

## Summary

Start with the existing Claude Code adapter. Try the same review inside
a Claude Code session, then carry the identical question, draft and
evidence to Codex CLI. Compare the answers with a hand-labelled example
before choosing a shared interface. Keep a recipe if that is enough.

## Motivation

The [existing adapter](../../plugins/writfold/adapter/claude_code.py)
already transports an invocation. The [recorded example](../../fixtures/harness/claude-code/agent-example.transcript.txt)
found a 5 ms to 50 ms change. `report.read` stayed open and the
freshness check counted zero tokens. The
[fake CLI](../../fixtures/harness/fake-claude.sh) always reports
consistency. These two workers make a useful pair for checking that an
adapter can carry both a good review and a bad one.

## Behaviour

Ask “Does this preserve the default?” and give the author one opportunity
to revise the draft using the findings. The desired display could read as
follows. This is a sketch for the exercise, separate from Writfold CLI output.

> The report belongs to this review. A person still needs to read it.
>
> **Configurable** — E2 reads the setting.
>
> **Preserves 5 ms** — E1 says 5 ms. E2 falls back to 50 ms. Correct the draft.
>
> **Safe for all callers** — No caller evidence was provided. Leave this open.

Use two separate runs. In one, require `invocation.bound` on the
report and leave the negative report ready once that check passes. In
the other also require a person's `report.read` and leave the report
blocked pending review. Use the stricter citation control in the companion
RFC on the author's draft in both cases. Always show the report's status
independently of its findings.

## Design

### 1. Establish the baseline without a provider

From the repository root with `writfold`, Git and Python 3 on PATH, use
the existing [rehearsal](../guide/recipes/claude-code-rehearsal.sh).

```sh
tmp=$(mktemp -d)
sh docs/guide/recipes/claude-code-rehearsal.sh "$tmp/offline"
```

The script expects a new child directory. It uses the fake CLI by default,
exercises two inconsistent decisions and demonstrates checklist coverage.
It does not exercise the proposed assertion checks. Keep that demonstration
intact. Use a separate disposable run for this exercise, without the final
cover or attestation steps. Test the 5/50 change and the unchanged 5/5
control before any live call.

### 2. Prepare once for each attempt

Use a disposable KB, an open run and a current review step owing the
report mode. Use the [existing reviewer example](../guide/agents.md#deliver-the-report-bound-to-its-invocation)
as a starting point. In the new fixture give the reviewer only the files
needed for this question. The author uses `kb find` and `kb why`, opens
the sources and produces the bounded review input. The parent keeps the
answer key outside the worker's accessible files.

The following commands show the intended orchestration using today's
interfaces. `ROOT` names the checkout, `WORK` a fresh directory outside
the KB, `RUN` the explicit run, and `PROFILE` and `MODE` the fixture's
reviewer and report mode. In `WORK/input` the parent prefixes the frozen
task with that attempt's unique header as described in the companion RFC.

```sh
writfold kb plan status --run "$RUN" --json
writfold kb agent inspect "$PROFILE" --json
writfold kb agent prepare "$PROFILE" --run "$RUN" \
  --input "$WORK/input" --out "$WORK/pkg" --json
```

Take the top-level `invocation` ID from this JSON response. Check the
run's recorded
invocation against the package copy. Independently recalculate the input
and [package digest](../../crates/writfold-kb/src/agents/package.rs)
over `instructions.md`, `input` and optional `packet.md` in that order.
Use each filename followed by the eight-byte big-endian length and the
file bytes. The record itself sits outside this digest. Reject symlinks,
unexpected substitutions, missing files and a changed closure. The
existing adapter reads a package without performing this full comparison.

Hold an attempt-specific output path and associate it with the original
run, step, invocation and input digest. Check again before importing the
answer. Never select the newest run, package or candidate by directory
order. A retry gets another invocation. Use `--retry-of` only for an
actual retry in that run.

### 3. Claude Code in print mode

The [current bridge](../guide/claude-code-adapter.md) accepts these
commands. The second calls a live provider unless `--harness` selects
a stand-in. Run only with explicit opt-in on public synthetic inputs.

```sh
adapter="$ROOT/plugins/writfold/adapter/claude_code.py"
python3 "$adapter" export "$WORK/pkg" --model "$MODEL" > "$WORK/agent.json"
python3 "$adapter" run "$WORK/pkg" --model "$MODEL" --report "$WORK/reply.txt"
```

Start with text output containing a single proposed JSON reply. Parse
strictly. If formatting proves a recurring problem, try a separate wrapper
using [structured output](https://code.claude.com/docs/en/agent-sdk/structured-outputs)
and [CLI flags](https://code.claude.com/docs/en/cli-reference)
`-p --output-format json --json-schema`. Inspect the success envelope and
`structured_output` before applying the same checks. Preserve the existing
text adapter. A schema can constrain shape while an invented ID survives.

The current `kb.read` mapping provides `Read`, `Grep` and `Glob`. It
does not run Writfold queries. `--allowedTools` grants approvals. Restrict
built-ins separately, isolate settings, disable unneeded MCP servers and
exclude unrelated files. Use a clean environment with no uncontrolled
hooks or project instructions. Only the synthetic package should be
available for review. Check the actual tool set or decline the run. The
current adapter passes prompt text on the command line, another reason to
keep the exercise small and public.

### 4. Claude Code in an interactive session

Try a manual instruction first, using the
[prepared subagent recipe](../guide/agents.md#recipe-a-reviewer-the-harness-spawns-carries-a-prepared-invocation).

> Review the named draft against the supplied question. Prepare a fresh
> reviewer with the selected evidence. Return each disagreement and its
> source location. Leave edits and publication to me.

The parent prepares the package and launches the native Agent tool with
a fresh, restricted reviewer. Pass the approved package contents or an
accessible read-only copy. Give the reviewer no parent transcript, expected
labels or write privileges. Return the answer to the parent for validation.
Avoid spawning a second CLI inside the session.

If the manual path repeats enough work, try a local plugin
[skill](https://code.claude.com/docs/en/skills) named `/writfold:ground`
with `disable-model-invocation: true`. This name is proposed. The skill
orchestrates from the parent and delegates only the review. Keep ordinary
sessions unchanged. No hook starts a model or blocks a turn for review.

On [session start](../guide/hooks.md#what-session-start-injects), including
[after compaction](https://code.claude.com/docs/en/hooks), use a pointer
back to the specific run. Read `kb resume RUN --packet`, then resolve the
step, invocation and delivery from the run again. A partial packet needs
the omitted material or an explicit stop. After interruption, look for a
matching imported report before spending another call. If the original
input cannot be recovered, mark the attempt unresolved and offer a fresh
preparation. Ignore late replies from abandoned attempts.

### 5. Codex CLI as a portability check

Create a fresh invocation in an isolated copy. Compare the same task
bytes and rubric across hosts. Keep invocation IDs separate because
two live reports with different bytes for one invocation conflict.
Render the instructions followed by the optional packet and the input
as clearly delimited data. Reject unsupported tool or model mappings.

With a disposable Git working directory, an isolated configuration and
a schema for the same reply, try the following
[non-interactive command](https://developers.openai.com/codex/noninteractive/).

```sh
codex exec --ephemeral --sandbox read-only -c 'web_search="disabled"' \
  --output-schema "$WORK/reply.schema.json" \
  --output-last-message "$WORK/reply.json" - < "$WORK/prompt.txt"
```

Use the final message file. `--json` produces an event stream. Read-only
shell policy alone cannot exclude external integrations. Disable them
separately. Record host and adapter versions, actual constraints, requested
model and any reported substitution. Leave the resolved model unknown
if unobservable. Never infer equal permissions from matching profile names.

### 6. Validate, then deliver the report

Bound time, output bytes and attempts outside the worker. Quarantine a
failed, cancelled, timed-out, partial or malformed response. Check the
echoed attempt ID and task digest against the original pair. Reject a
swapped response even if the assertion and evidence IDs match. Never read
a leftover output file. For a valid response, preserve the raw reply
digest and render a human-readable `report.md` including the subject,
evidence locations, findings, limitations and invocation. Escape worker
text as data so it cannot introduce a citation or status tag. Keep raw
fixture material outside the KB.

Use ordinary commands in the parent. `INV` comes from preparation and
`CAND` from the `id` of the `delivery` row in this exact prepare result.
Inspect each result before the next call. Capture exit 2 and its JSON for
diagnosis.

```sh
writfold kb deliver prepare --mode "$MODE" --from "$WORK/report.md" \
  --invocation "$INV" --run "$RUN" --json
writfold kb deliver check "$CAND" --run "$RUN" --json
writfold kb deliver status "$CAND" --run "$RUN" --json
```

Inspect the matching live candidate, its bytes, `invocation.bound` and
each remaining obligation. A waived check cannot substitute for a verified
binding in the comparison. If `report.read` is open, leave it open.
Do not turn delivery into automatic cover, posting, attestation or plan
advancement. These commands write a review to its own exercise run only.

## Evidence and tests

A narrow offline probe on 16 December used the
[adapter at 21c85f1](https://github.com/writfold-dev/writfold/blob/21c85f1ff1e965e50ca267a998343c62ad35195f/plugins/writfold/adapter/claude_code.py)
with a synthetic package. Export repeated byte for byte. The fake CLI
called two inconsistent values consistent. A failing worker yielded no
new report. A stub that printed an open delivery on prepare and a blocked
one on check, exiting 2 on check, let the adapter's `deliver` exit 0.
The bridge accepts 0 and 2 from Writfold. This observation concerns
transport only. Neither a real Writfold run nor a model was used in that
probe.

| Case | Required observation |
|---|---|
| Valid negative report | Binding can pass while the author must reconsider a claim. |
| Structurally valid false support | The independent answer key catches it. Preserve the incorrect review. |
| One missing assertion or fabricated quote | The parent identifies the exact error before delivery. |
| Different run, step, package, rubric or edited draft | The response cannot be attached to the other subject. |
| Concurrent sessions, compaction, cancelled worker or late reply | No automatic retry, duplicate import or change of plan. |
| Changed source after clone and index rebuild | History remains readable. Show the changed or missing input. |

## Compatibility and reversibility

Nothing installs a new hook or changes a delivery default. Limit the
exercise to disposable runs because even an unchecked live report can
affect an existing delivery guard. Discard the isolated fixture and local
plugin to roll back. Keep the tests offline and require the usual unit
and quality checks for later implementation work.

## Alternatives

A model in every Stop hook would charge ordinary sessions and could
review the wrong draft. A new search service would duplicate the existing
CLI. A native runner first would commit to one host's conventions without
testing a second implementation. The existing observed gate recipe
remains useful for a single fixed policy.

## Rollout and decision

All work belongs to Later. Start with [#445](https://github.com/writfold-dev/writfold/issues/445),
try the interactive workflow in [#446](https://github.com/writfold-dev/writfold/issues/446)
and test portability in [#447](https://github.com/writfold-dev/writfold/issues/447).
Record the outcome on [#442](https://github.com/writfold-dev/writfold/issues/442).

Compare ordinary cited drafting with review on the same examples. For
each case record expected and returned claims, false support, false alarms,
misses, abstentions, corrections, calls, reviewer time, wall time and
available cost. Include failed attempts and label unrun cases. Keep the
answer key hidden until adjudication. Separate replay of saved replies
from new model calls.

Stop at documentation if explicit citations and one assertion per item do
as well. Retain a manual reviewer if it catches a real missed contradiction
without adding false support on the clean control. Repair any binding or
recovery failure before exploring automation. Consider a native interface
only if both hosts benefit and repeat the same preparation, validation and
recovery work. Carry that smallest shared part forward. Keep tool grants,
launch flags, wire envelopes and session hooks in adapters. A small set
of examples supports a design choice, never a general accuracy claim.

## Unresolved questions

None for these exercises. Whether either integration earns a permanent
place in the product depends on the recorded results.

## Decision log

- 2026-12-16. Accepted under standing owner policy for an opt-in host
  exercise. No production provider, release requirement or new runner
  is authorised by this decision.
