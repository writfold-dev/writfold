# Observable transitions through the knowledge cycle

Draft companion to [the cycle RFC](../2026-11-30-knowledge-to-improvement-cycle.md).
#258 owns this composition specification and its reference traces; #255/#256/#257
and existing #108/#110 own the component decisions. No generic runtime phase
machine or second event ledger is introduced.

## Existing foundation

At main df4a4629dbf5cedb1092079b4e2898054cc266e6, plan advancement, skips,
splices, bounded rounds and invocation binding already have pure decision
kernels. RunGraph, Loop and Invocation have bounded protocol models.
[Assurance](../../guide/assurance.md) distinguishes the proofs from tested
parsing/folding/IO and from model assumptions.

The [existing calculus](../2026-11-25-agent-vocabulary/calculus.md) explicitly
requires a postcondition to be judged again where a later operation needs it:
evidence freshness is not monotone across subject changes. Earlier grooming
removed stored worker phases that Writfold cannot observe. Keep that decision.

[Law L / passage](../2026-11-29-run-records.md) is accepted but not implemented
at the reviewed snapshot. It provides the planned shared distinction between a
clean passage, a named/reasoned exception and refusal. Reuse its owner #241;
do not declare the draft operation shipped or duplicate it here.

## A specification of observable events

A view is derived from retained records, the current subject, definition and
policy pins, and explicitly supplied external observations. An event names
the operation, exact input references, judgment, and record written, if any.
An unavailable worker result is unknown; it is not evidence that the worker
ran, failed, returned or stopped.

| Observable transition | Required judgment at that site | Durable result / owner |
|---|---|---|
| Author or import knowledge | Identity, supported vocabulary/profile and input coverage; preserve proposed origin | Records / #255, candidate intake #140 |
| Qualify a claim for a named use | Scope, evidence class, source standing, disposition and declared conflicts | Exact eligible claim reference / #256, #139 |
| Bind a plan premise | Complete required inventory; exact claim, subject, ontology and policy revisions | Binding and reason / #257 |
| Prepare/admit a declared operation | Re-evaluate requirements at its site; use the current subject and policy | Existing invocation/guard/advance record; #257 adds premise input |
| Record an outcome | Bind the actual report/check to invocation, subject and definitions | Existing receipt/report; no automatic advance |
| Propose and review a lesson | Keep scope, uncertainty and lineage; explicit disposition | Canonical lesson/proposal / #108, supported by #256 |
| Reuse a lesson or revise procedure | Recheck applicability and exact revision; amendments preserve required work | Later-use record / #108; separate procedure change / #110 and ordinary policy review |

These are available transitions with contracts, not a compulsory seven-phase
sequence. A task can research again, stop blocked, reject a lesson, or produce
no lesson. The harness chooses and performs actions; Writfold records and judges
what it is shown. The domain graph's edges do not become execution-order edges.

## Composition obligations

State the small laws in Calculus before wiring new decisions, and link each
participating Aeneas kernel. The following are proposed obligations, not
theorems already present:

- cycle_admission_has_binding: each admitted knowledge-dependent transition
  names the requirement set, subject, policy and supporting claim/definition
  revisions that its admission actually judged.
- cycle_no_evidence_promotion: retaining, projecting, summarizing or reusing a
  record preserves its evidence class; a reported assertion is not a checked
  result merely because a later record cites it.
- cycle_rechecks_at_use: admission uses current facts under the exact binding;
  a previous step's pass cannot discharge a later requirement after drift.
- cycle_history_survives_drift: current ineligibility never deletes or rewrites
  the fact that a historical transition was recorded under earlier inputs.
- cycle_policy_changes_explicit: proposed or accepted knowledge cannot alter
  the operative rule/skill/plan closure without its separate recorded change.
- cycle_exceptions_remain_exceptions: a recorded waiver/skip/incomplete close
  is never projected as a clean pass; use the existing evidence laws and the
  passage law as it becomes available.
- cycle_projection_preserves_judgment: equal retained source snapshots and
  explicitly equal external facts yield the same derived admission view;
  rebuilding an index grants neither acceptance nor new evidence.

Prove these as a composition/refinement specification over the actual operation
contracts. Do not posit an arbitrary transition(State, Event, Facts) kernel
that the product never calls. The source-to-kernel fact gathering and the
event fold remain tested boundaries unless separately proved. In particular,
no theorem may assume the production fold is already a proved refinement.

An illustrative safety claim: every recorded advance governed by premise P
was admitted using P's exact qualifying inputs at that advance. This does not
mean P remains current forever, the world matches an assertion, or a worker
cannot bypass the cooperating interface.

There is no unconditional progress theorem. A harness may stop, evidence may
remain unavailable, and a loop can exhaust its bounds. Any future liveness
claim must name fairness, environment and scheduling assumptions.

## Traces required before claiming the cycle is supported

| Trace | Expected observation |
|---|---|
| Authored claim -> bound premise -> check -> reviewed lesson -> later use | Every link names exact IDs/revisions; later outcome is separate |
| Source/shape/policy changes after preparation | Current admission withheld or re-judged; old completion retained |
| Report arrives for another invocation/step | It cannot satisfy this operation |
| Same assertion appears in two summaries | It does not become two independent evidence sources |
| No input file / no applicable shape / truncated checker report | Unknown or missing coverage, never a vacuous pass |
| Conflicting claims arrive after a Git merge | Ambiguity is visible; no timestamp-selected truth |
| Agent proposes "skip this gate next time" | Knowledge proposal only; existing gate remains owed |
| Lesson rejected or no lesson justified | Run can retain an honest outcome without manufactured learning |
| Run closes by an explicitly allowed exception | Exception remains distinguishable from clean passage |
| Crash between a new binding and advancement, if introduced | Existing write protocol or its explicit extension preserves the binding invariant |

Only extend RunGraph/Invocation/KbWrite when a selected implementation introduces
new atomicity or crash points. Use one model per actual protocol rather than a
large simulated agent that assumes model behavior. The deterministic fixture
does not reopen the paused #112/#141 evaluation programme.

## Concrete objects and guardrail examples

The [worked notions](worked-notions.md) show the records participating in these
transitions, all five existing gate classes, a strict gate/guard example, and
structurally valid data that still cannot discharge an obligation. The
[proof plan](proof-plan.md) states the policy-parametric admission law, including
accepted exceptions and operation-specific empty-universe rules. Existing
zero-gate plan steps remain valid; a missing required checker target does not.
