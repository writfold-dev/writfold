#!/usr/bin/env python3
"""Mutant calibration for the `proofs` gate (docs/writfold/aeneas.md).

Every moved kernel function gets at least one semantic mutation of its Rust
source. For each: copy the crate, apply the mutation, translate it exactly as
the gate does (proofs/extract.sh), build the theorems against the mutated
translation in a scratch copy of the lake project, and require the build to
FAIL inside the named theorem(s) — no other theorem may fail, and the
translation itself must still type-check. A proof that survives its mutant
proves nothing; a failure anywhere else is noise, not calibration.
"""
from dataclasses import dataclass
from pathlib import Path
import ast
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib

from lean_build import JOBS, PIN, calibrate_all, failing_files, failing_theorems, run, selection, slices

ROOT = Path(__file__).resolve().parent.parent
PROOFS = ROOT / "proofs"
KERNEL = ROOT / "crates" / "writfold-core"


@dataclass(frozen=True)
class Mutant:
    name: str
    file: str
    before: str
    after: str
    fails: tuple[str, ...]


MUTANTS = (
    # Direct reads (#146, #452). Each named binding independently matters.
    Mutant("read-no-invocation", "native/read.rs", "c.invocation,", "Fact::Met,",
           ("Writfold.Core.Conform.contract_implements",)),
    Mutant("read-no-closure", "native/read.rs", "c.closure,", "Fact::Met,",
           ("Writfold.Core.Conform.contract_implements",)),
    Mutant("read-no-package", "native/read.rs", "c.package,", "Fact::Met,",
           ("Writfold.Core.Conform.contract_implements",)),
    Mutant("read-no-profile", "native/read.rs", "c.profile,", "Fact::Met,",
           ("Writfold.Core.Conform.contract_implements",)),
    Mutant("read-no-attempt", "native/read.rs", "c.attempt,", "Fact::Met,",
           ("Writfold.Core.Conform.contract_implements",)),
    Mutant("read-no-subject", "native/read.rs", "c.subject,", "Fact::Met,",
           ("Writfold.Core.Conform.contract_implements",)),
    Mutant("read-no-request", "native/read.rs", "c.request,", "Fact::Met,",
           ("Writfold.Core.Conform.contract_implements",)),
    Mutant("read-no-reply", "native/read.rs", "c.reply,", "Fact::Met,",
           ("Writfold.Core.Conform.contract_implements",)),
    Mutant("read-no-input-shape", "native/read.rs", "c.input_shape,", "Fact::Met,",
           ("Writfold.Core.Conform.contract_implements",)),
    Mutant("read-no-output-shape", "native/read.rs", "c.output_shape,", "Fact::Met,",
           ("Writfold.Core.Conform.contract_implements",)),
    Mutant("read-contract-never", "native/read.rs", "c.output_shape,", "Fact::Unmet,",
           ("Writfold.Core.Conform.contract_implements",)),
    Mutant("read-not-text", "native/read.rs", "reported else {\n        return false;",
           "reported else {\n        return true;", ("Writfold.Core.Conform.extent_implements",)),
    Mutant("read-size", "native/read.rs", "size != source.len()", "size > source.len()",
           ("Writfold.Core.Conform.extent_implements",)),
    Mutant("read-begin", "native/read.rs", "actual.begin != wanted.begin", "actual.begin > wanted.begin",
           ("Writfold.Core.Conform.extent_implements",)),
    Mutant("read-end", "native/read.rs", "actual.end != wanted.end", "actual.end > wanted.end",
           ("Writfold.Core.Conform.extent_implements",)),
    Mutant("read-stop", "native/read.rs", "(Stop::Lines, Stop::Lines)", "(Stop::Lines, _)",
           ("Writfold.Core.Conform.extent_implements",)),
    Mutant("read-ignore-bytes", "native/read.rs", "crate::bytes::same(&source[wanted.begin..wanted.end], text)",
           "text.len() == wanted.end - wanted.begin", ("Writfold.Core.Conform.extent_implements",)),
    Mutant("read-no-grant", "native/read.rs", "a.granted,", "Fact::Met,",
           ("Writfold.Core.Conform.read_admit_implements",)),
    Mutant("read-inactive", "native/read.rs", "a.active,", "Fact::Met,",
           ("Writfold.Core.Conform.read_admit_implements",)),
    Mutant("read-skip-delivery", "native/read.rs", "site::decide(a.delivery,", "site::decide(a.rules,",
           ("Writfold.Core.Conform.read_admit_implements",)),
    Mutant("read-skip-rules", "native/read.rs", "site::decide(a.rules,", "site::decide(a.delivery,",
           ("Writfold.Core.Conform.read_admit_implements",)),
    Mutant("read-open", "native/read.rs", "a.rules, Posture::Deny", "a.rules, Posture::Open",
           ("Writfold.Core.Conform.read_admit_implements",)),
    Mutant("read-other-approval", "native/read.rs", "answer == key", "answer != key",
           ("Writfold.Core.Conform.read_admit_implements",)),
    Mutant("read-override-deny", "native/read.rs", "if let Decision::Ask = decision",
           "if let Decision::Deny = decision", ("Writfold.Core.Conform.read_admit_implements",)),
    Mutant("read-deny-all", "native/read.rs", "a.live,", "Fact::Unmet,",
           ("Writfold.Core.Conform.read_admit_implements",)),
    # Effect kernels (#455, #456, #468, #478): one or more per extracted function.
    Mutant("splice-occurs-skip-last", "native/splice.rs", "    while i < before.len() {",
           "    while i + 1 < before.len() {", ("Writfold.Core.Conform.splice_occurs_loop_spec",)),
    Mutant("splice-first-of-many", "native/splice.rs",
           "Hits::One(_) | Hits::Many => return Hits::Many,", "Hits::One(_) | Hits::Many => return first,",
           ("Writfold.Core.Conform.splice_locate_spec",)),
    Mutant("splice-copy-unguarded", "native/splice.rs", " && out.len() < usize::MAX {", " {",
           ("Writfold.Core.Conform.splice_copy_spec", "Writfold.Core.Conform.splice_copy_total")),
    Mutant("splice-same-generation", "native/splice.rs", " || seen_generation != generation", "",
           ("Writfold.Core.Conform.splice_fresh_spec",)),
    Mutant("splice-create-overwrites", "native/splice/batch.rs", "    if present {", "    if false {",
           ("Writfold.Core.Conform.create_implements",)),
    Mutant("splice-batch-known-skip-last", "native/splice/batch.rs", "    while i < n {",
           "    while i + 1 < n {", ("Writfold.Core.Conform.batch_all_known_loop_spec",)),
    Mutant("splice-batch-ignore-read", "native/splice/batch.rs",
           "            if !all_known(known, at, edit.before.len()) {", "            if false {",
           ("Writfold.Core.Conform.batch_all_known_loop_spec",
            "Writfold.Core.Conform.batch_all_known_spec")),
    Mutant("splice-batch-skip-unmatched", "native/splice/batch.rs",
           "            Stepped::Balked(why) => return Edited::Refused(why, n),",
           "            Stepped::Balked(_) => {}",
           ("Writfold.Core.Conform.apply_all_loop_spec", "Writfold.Core.Conform.apply_all_implements")),
    Mutant("splice-batch-original-bytes", "native/splice/batch.rs",
           "        match step(&bytes, &flags, &edits[n]) {", "        match step(text, known, &edits[n]) {",
           ("Writfold.Core.Conform.apply_all_loop_spec", "Writfold.Core.Conform.apply_all_implements")),
    Mutant("grants-join", "native/grants.rs", "write: asked.write && parent.write,",
           "write: asked.write || parent.write,", ("Writfold.Core.Conform.meet_implements",)),
    Mutant("grants-no-spawn-check", "native/grants.rs", "if !parent.spawn {", "if !parent.read {",
           ("Writfold.Core.Conform.child_implements",)),
    Mutant("grants-network-reads-shell", "native/grants.rs", "Effect::Network => g.network,",
           "Effect::Network => g.shell,", ("Writfold.Core.Conform.allows_implements",)),
    Mutant("grants-lend-copies-plan", "native/grants.rs", "        let kept = if kid.plan {", "        let kept = if false {",
           ("Writfold.Core.Conform.lend_implements",)),
    Mutant("grants-lend-no-spawn-check", "native/grants.rs", "    if parent.spawn {\n        let kid", "    if true {\n        let kid", ("Writfold.Core.Conform.lend_implements",)),
    Mutant("grants-give-back-forgets", "native/grants.rs", "        plan: kept.plan || kid.plan,",
           "        plan: kept.plan,", ("Writfold.Core.Conform.give_back_implements",)),
    Mutant("grants-within-ignores-grant", "native/grants.rs", "    if allows(held, effect) {", "    if true {",
           ("Writfold.Core.Conform.within_implements",)),
    Mutant("grants-kb-gate-is-read", "native/grants.rs", "            Verb::Gate => Effect::Gate,",
           "            Verb::Gate => Effect::Kb,", ("Writfold.Core.Conform.effect_of_implements",)),
    Mutant("mail-route-first-wins", "native/mail.rs", "    if live == 1 {", "    if live >= 1 {",
           ("Writfold.Core.Conform.route_implements",)),
    Mutant("mail-route-ended-queues", "native/mail.rs", "    } else if ended > 0 {\n        Route::Ended",
           "    } else if ended > 0 {\n        Route::Queue", ("Writfold.Core.Conform.route_implements",)),
    Mutant("mail-end-keeps", "native/mail.rs", "        bounced: waiting,\n        kept: 0,",
           "        bounced: 0,\n        kept: waiting,", ("Writfold.Core.Conform.at_end_implements",)),
    Mutant("run-readonly-runs", "native/run.rs", "if let Worker::ReadOnly = worker {",
           "if let Worker::Writer = worker {", ("Writfold.Core.Conform.run_admit_implements",)),
    Mutant("run-any-grant", "native/run.rs", "Uncontained::Grant(true) => Admission::Run {",
           "Uncontained::Grant(_) => Admission::Run {", ("Writfold.Core.Conform.run_admit_implements",)),
    Mutant("run-reserved-allowed", "native/run.rs",
           "Landed::Outside | Landed::Reserved => return Attribution::Violation,",
           "Landed::Outside => return Attribution::Violation,\n            Landed::Reserved => {}",
           ("Writfold.Core.Conform.attribute_implements",)),
    Mutant("run-gap-counts", "native/run.rs", "    if !complete {", "    if complete && !complete {",
           ("Writfold.Core.Conform.attribute_implements",)),
    Mutant("run-command-credits", "native/run.rs", "Producer::Command | Producer::Tool => false,",
           "Producer::Command => true,\n        Producer::Tool => false,", ("Writfold.Core.Conform.credits_implements",)),
    Mutant("retry-after-body", "native/retry.rs", "if body_started || made >= ATTEMPTS {",
           "if made >= ATTEMPTS {", ("Writfold.Core.Conform.retry_admit_implements",)),
    Mutant("retry-fourth-attempt", "native/retry.rs", "made >= ATTEMPTS", "made > ATTEMPTS",
           ("Writfold.Core.Conform.retry_admit_implements",)),
    Mutant("retry-quota-429", "native/retry.rs", "429 => !quota,", "429 => true,",
           ("Writfold.Core.Conform.retry_safe_status_implements",)),
    Mutant("retry-status-501", "native/retry.rs", "500 | 502 | 503 | 504 => true,",
           "500 | 501 | 502 | 503 | 504 => true,",
           ("Writfold.Core.Conform.retry_safe_status_implements",)),
    Mutant("retry-wait-uncapped", "native/retry.rs",
           "                } else {\n                    MAX_WAIT_S\n                }),",
           "                } else {\n                    asked\n                }),", ("Writfold.Core.Conform.retry_admit_implements",)),
    Mutant("retry-other-retried", "native/retry.rs", "Failure::Other => None,",
           "Failure::Other => Some(backoff(made)),", ("Writfold.Core.Conform.retry_admit_implements",)),
    Mutant("retry-backoff-flat", "native/retry.rs", "1 => 2,", "1 => 1,",
           ("Writfold.Core.Conform.retry_backoff_implements",)),
    Mutant("receipt-range-whole", "native/receipt.rs", "if wanted.begin == 0 && wanted.end == size {",
           "if wanted.end == size {", ("Writfold.Core.Conform.cover_implements",)),
    Mutant("receipt-gap-part", "native/receipt.rs", "return Cover::Unknown;", "return Cover::Partial(0);",
           ("Writfold.Core.Conform.cover_implements",)),
    Mutant("receipt-search-cut-complete", "native/receipt.rs", "        && cut == 0\n", "\n",
           ("Writfold.Core.Conform.search_cover_implements",)),
    Mutant("receipt-search-skip-uncounted", "native/receipt.rs", "        && skipped.ignored == 0\n", "\n",
           ("Writfold.Core.Conform.search_cover_implements",)),
    Mutant("receipt-search-saw", "native/receipt.rs", "pub fn search_saw(_found: Found, _recorded: bool, _whole: bool) -> bool {\n    false",
           "pub fn search_saw(_found: Found, _recorded: bool, _whole: bool) -> bool {\n    _recorded",
           ("Writfold.Core.Conform.search_saw_implements",)),
    Mutant("receipt-saw-unrecorded", "native/receipt.rs", "    if !recorded {", "    if recorded && !recorded {",
           ("Writfold.Core.Conform.saw_implements",)),
    Mutant("receipt-part-meets-whole", "native/receipt.rs", "Cover::Partial(_) => !whole,",
           "Cover::Partial(_) => true,", ("Writfold.Core.Conform.saw_implements",)),
    # The turn kernel (#464): each named law's implementation mutant, plus the
    # stop bound's arithmetic and general admission's third site.
    Mutant("turn-dispatch-on-ask", "native/turn.rs", "Decision::Ask => (turn, Output::AskOperator(call, wait)),",
           "Decision::Ask => (at(turn, Phase::Running(call)), Output::Dispatch(call)),",
           ("Writfold.Core.Conform.step_implements",)),
    Mutant("turn-release-on-returned", "native/turn.rs",
           "at(turn, Phase::Settling(call, wait)),\n                    Output::Record(call, wait),",
           "at(turn, Phase::Model),\n                    Output::Release(call),", ("Writfold.Core.Conform.step_implements",)),
    Mutant("turn-no-deadline-while-judging", "native/turn.rs",
           "if answered.0 == wait.0 {\n                (at(turn, Phase::Model), Output::Refuse(call))",
           "if false {\n                (at(turn, Phase::Model), Output::Refuse(call))",
           ("Writfold.Core.Conform.step_implements",)),
    Mutant("turn-other-verdict", "native/turn.rs",
           "if answered.0 == wait.0 {\n                judged(turn, call, wait, decision)",
           "if answered.0 == answered.0 {\n                judged(turn, call, wait, decision)",
           ("Writfold.Core.Conform.step_implements",)),
    Mutant("turn-stale-prompt", "native/turn.rs",
           "if answered.0 == wait.0 {\n                prompted(turn, decision)",
           "if answered.0 == answered.0 {\n                prompted(turn, decision)",
           ("Writfold.Core.Conform.step_implements",)),
    Mutant("turn-count-from-zero", "native/turn.rs", "(at(turn, Phase::Model), Output::Release(call))",
           "(Turn { phase: Phase::Model, blocked: 0 }, Output::Release(call))",
           ("Writfold.Core.Conform.step_implements",)),
    Mutant("turn-settle-on-done", "native/turn.rs",
           "Input::Done(wait) => (at(turn, Phase::Stopping(wait)), Output::JudgeStop(wait)),",
           "Input::Done(_) => ended(Ended::Settled),", ("Writfold.Core.Conform.step_implements",)),
    Mutant("turn-unbounded-stop", "native/turn.rs", "if turn.blocked < limit {", "if turn.blocked <= limit {",
           ("Writfold.Core.Conform.turn_stop_spec",)),
    # Budgets for children (#525): each law's implementation mutant.
    Mutant("budget-none-nonempty", "native/budget.rs", "    root(0, 0)\n", "    root(1, 0)\n",
           ("Writfold.Core.Conform.budget_none_spec",)),
    Mutant("budget-larger-grant", "native/budget.rs", "    let grant = if asked < parent.fuel {",
           "    let grant = if asked > parent.fuel {", ("Writfold.Core.Conform.budget_child_spec",)),
    Mutant("budget-depth-ignored", "native/budget.rs", "    if parent.depth == 0 {", "    if false {",
           ("Writfold.Core.Conform.budget_child_spec",)),
    Mutant("budget-fanout-ignored", "native/budget.rs", "    if parent.live >= max_live {", "    if false {",
           ("Writfold.Core.Conform.budget_child_spec",)),
    Mutant("budget-reserve-forgotten", "native/budget.rs", "        reserved: parent.reserved + grant,",
           "        reserved: parent.reserved,", ("Writfold.Core.Conform.budget_child_spec",)),
    Mutant("budget-spend-below-zero", "native/budget.rs", "    if budget.fuel == 0 {", "    if false {",
           ("Writfold.Core.Conform.budget_spend_spec",)),
    Mutant("budget-refund-twice", "native/budget.rs", "    if !kid.open || parent.live == 0",
           "    if parent.live == 0", ("Writfold.Core.Conform.budget_refund_spec",)),
    Mutant("budget-refund-keeps-open", "native/budget.rs", "        fuel: 0,\n        open: false,\n        ..kid",
           "        fuel: 0,\n        open: true,\n        ..kid", ("Writfold.Core.Conform.budget_refund_spec",)),
    # Several calls in one model step (#523): each law's implementation mutant.
    Mutant("batch-empty-not-empty", "native/batch.rs", "        size: 0,\n", "        size: 1,\n",
           ("Writfold.Core.Conform.batch_empty_spec",)),
    Mutant("batch-request-early", "native/batch.rs", "    if batch.released == batch.size {",
           "    if batch.released + 1 >= batch.size {", ("Writfold.Core.Conform.batch_next_spec",)),
    Mutant("batch-release-last", "native/batch.rs", "    let slot = batch.slots[batch.released];",
           "    let slot = batch.slots[batch.size - 1];", ("Writfold.Core.Conform.batch_next_spec",)),
    Mutant("batch-skip-unanswered", "native/batch.rs",
           "Slot::Open | Slot::Live(_) => (batch, Output::Wait),",
           "Slot::Open | Slot::Live(_) => (\n            Batch {\n                released: batch.released + 1,\n                ..batch\n            },\n            Output::Wait,\n        ),",
           ("Writfold.Core.Conform.batch_next_spec",)),
    Mutant("batch-limit-ignored", "native/batch.rs", "} else if n > limit || n > MAX_CALLS {",
           "} else if n > MAX_CALLS {", ("Writfold.Core.Conform.batch_open_spec",)),
    Mutant("batch-capacity-ignored", "native/batch.rs", "} else if n > limit || n > MAX_CALLS {",
           "} else if n > limit {", ("Writfold.Core.Conform.batch_open_spec",)),
    Mutant("batch-second-open", "native/batch.rs", "    if batch.size != 0 || n == 0 {",
           "    if n == 0 {", ("Writfold.Core.Conform.batch_open_spec",)),
    Mutant("batch-interrupt-first", "native/batch.rs", "        (empty(), Output::End(Ended::Interrupted))",
           "        (put(batch, 0, Slot::Open), Output::End(Ended::Interrupted))",
           ("Writfold.Core.Conform.batch_interrupt_spec",)),
    Mutant("batch-answer-stays-live", "native/batch.rs", "put(batch, pos, Slot::Answered(call)),",
           "put(batch, pos, Slot::Live(next.phase)),", ("Writfold.Core.Conform.batch_delegate_spec",)),
    Mutant("batch-position-past-size", "native/batch.rs", "|| pos >= batch.size {",
           "|| pos > batch.size {", ("Writfold.Core.Conform.batch_call_spec",)),
    Mutant("batch-put-ignores-position", "native/batch.rs", "        batch.slots[pos] = slot;",
           "        batch.slots[0] = slot;", ("Writfold.Core.Conform.batch_put_spec",)),
    Mutant("admit-skip-hooks", "native.rs", "let own = site::decide(hooks, Posture::Deny);",
           "let own = Decision::Pass;", ("Writfold.Core.Conform.admit_implements",)),
    Mutant("admit-hooks-open", "native.rs", "site::decide(hooks, Posture::Deny)",
           "site::decide(hooks, Posture::Open)", ("Writfold.Core.Conform.admit_implements",)),
    # Core's policy at the harness's sites, checkpoint.fresh and the kinds key
    # (#483, #466, #474, #476): each kernel's mutant breaks its link.
    Mutant("policy-kb-posture", "native/policy.rs", "site::stricter(Posture::Deny, kb)", "kb",
           ("Writfold.Core.Conform.site_judge_implements",)),
    Mutant("policy-ignore-pin", "native/policy.rs", "if !guard::met(pin) {", "if false && !guard::met(pin) {",
           ("Writfold.Core.Conform.site_judge_implements",)),
    Mutant("policy-escalate-early", "native/policy.rs", "if refused < limit {", "if refused <= limit {",
           ("Writfold.Core.Conform.escalate_implements",)),
    Mutant("policy-escalate-passes", "native/policy.rs", "Decision::Ask => Decision::Ask,",
           "Decision::Ask => Decision::Pass,", ("Writfold.Core.Conform.escalate_implements",)),
    Mutant("policy-rule-escalates", "native/policy.rs", "Refusal::Rule => Decision::Deny,",
           "Refusal::Rule => Decision::Ask,", ("Writfold.Core.Conform.escalate_implements",)),
    Mutant("policy-satisfy-twice", "native/policy.rs", "if !satisfiable || satisfied {", "if !satisfiable {",
           ("Writfold.Core.Conform.prerequisite_implements",)),
    Mutant("policy-unknown-passes", "native/policy.rs", "Fact::Unknown => Prereq::Owed,",
           "Fact::Unknown => Prereq::Pass,", ("Writfold.Core.Conform.prerequisite_implements",)),
    Mutant("policy-undeclared-skill-loads", "native/policy.rs", "Fact::Unmet | Fact::Unknown => Need::Other,",
           "Fact::Unmet | Fact::Unknown => Need::DeclaredSkill,", ("Writfold.Core.Conform.policy_need_implements",)),
    Mutant("policy-host-satisfies-other", "native/policy.rs", "Need::Other => all = false,", "Need::Other => {}",
           ("Writfold.Core.Conform.host_satisfiable_loop_spec",)),
    Mutant("policy-host-satisfies-nothing", "native/policy.rs", "if !clear || needs.is_empty() {", "if !clear {",
           ("Writfold.Core.Conform.host_satisfiable_implements",)),
    Mutant("checkpoint-quiet-covers", "guard/checkpoint.rs", "Line::Quiet => {}", "Line::Quiet => fresh = true,",
           ("Writfold.Core.Conform.checkpoint_loop_spec",)),
    Mutant("checkpoint-partial-unmet", "guard/checkpoint.rs", "return Fact::Unknown;", "return Fact::Unmet;",
           ("Writfold.Core.Conform.checkpoint_fresh_implements",)),
    Mutant("kind-doubt-skips", "rulescope/kind.rs", "return Fact::Unknown;", "return Fact::Unmet;",
           ("Writfold.Core.Conform.kind_fact_implements",)),
    Mutant("kind-other-kind", "rulescope/kind.rs", "if code(listed[index]) == wanted {",
           "if code(listed[index]) != wanted {",
           ("Writfold.Core.Conform.kind_loop_spec",)),
    Mutant("kind-unkeyed-skips", "rulescope/kind.rs", "return applies(Fact::Met, Fact::Unmet);",
           "return applies(Fact::Unmet, Fact::Unmet);", ("Writfold.Core.Conform.in_kind_scope_implements",)),
    # Native starts (#452): both an unjustified positive and a false negative matter.
    Mutant("native-other-key", "native.rs", "if actual == wanted", "if actual != wanted",
           ("Writfold.Core.Conform.called_loop_spec",)),
    Mutant("native-grant-starts", "native.rs", "Observation::Grant | Observation::Denied => {}",
           "Observation::Grant => return Fact::Met, Observation::Denied => {}",
           ("Writfold.Core.Conform.called_loop_spec",)),
    Mutant("native-denial-starts", "native.rs", "Observation::Grant | Observation::Denied => {}",
           "Observation::Denied => return Fact::Met, Observation::Grant => {}",
           ("Writfold.Core.Conform.called_loop_spec",)),
    Mutant("native-lost-intent", "native.rs", "Observation::Pending | Observation::Gap => complete = false,",
           "Observation::Pending => {}, Observation::Gap => complete = false,",
           ("Writfold.Core.Conform.called_loop_spec",)),
    Mutant("native-early-gap", "native.rs", "Observation::Pending | Observation::Gap => complete = false,",
           "Observation::Pending => complete = false, Observation::Gap => return Fact::Unknown,",
           ("Writfold.Core.Conform.called_loop_spec",)),
    Mutant("native-no-seal", "native.rs", "let mut complete = sealed;", "let mut complete = true;",
           ("Writfold.Core.Conform.called_implements",)),
    Mutant("native-no-key", "native.rs", "return Fact::Unknown;", "return Fact::Unmet;",
           ("Writfold.Core.Conform.called_implements",)),
    # catalog (#84): a foreign slot is never written; a collision is a conflict
    Mutant("catalog-foreign-replaced", "catalog.rs",
           '        Owner::Foreign => {\n            if slot.wanted {\n                Action::Conflict\n            } else {\n                Action::Keep\n',
           '        Owner::Foreign => {\n            if slot.wanted {\n                Action::Replace\n            } else {\n                Action::Keep\n',
           ("Writfold.Core.Catalog.action_spec", "Writfold.Core.Catalog.replace_remove_only_owned", "Writfold.Core.Catalog.foreign_never_written",)),
    Mutant("catalog-foreign-removed", "catalog.rs",
           '        Owner::Foreign => {\n            if slot.wanted {\n                Action::Conflict\n            } else {\n                Action::Keep\n',
           '        Owner::Foreign => {\n            if slot.wanted {\n                Action::Conflict\n            } else {\n                Action::Remove\n',
           ("Writfold.Core.Catalog.action_spec", "Writfold.Core.Catalog.replace_remove_only_owned", "Writfold.Core.Catalog.foreign_never_written",)),
    # catalog: on its own slots the delta is exact
    Mutant("catalog-owned-keeps-unwanted", "catalog.rs",
           '            if !slot.wanted {\n                Action::Remove',
           '            if !slot.wanted {\n                Action::Keep',
           ("Writfold.Core.Catalog.action_spec", "Writfold.Core.Catalog.owned_delta_exact",)),
    Mutant("catalog-owned-rewrites-unchanged", "catalog.rs",
           '            } else if slot.equal {\n                Action::Keep',
           '            } else if slot.equal {\n                Action::Replace',
           ("Writfold.Core.Catalog.action_spec", "Writfold.Core.Catalog.owned_delta_exact",)),
    Mutant("catalog-creates-over-nothing-unwanted", "catalog.rs",
           '            if slot.wanted {\n                Action::Create\n            } else {\n                Action::Keep',
           '            if slot.wanted {\n                Action::Create\n            } else {\n                Action::Create',
           ("Writfold.Core.Catalog.action_spec", "Writfold.Core.Catalog.create_only_absent", "Writfold.Core.Catalog.absent_unwanted_kept",)),
    # catalog: partial input is never empty, a conflict never clean, drift never clean
    Mutant("catalog-partial-as-empty", "catalog.rs",
           '    if !complete || conflict {',
           '    if conflict {',
           ("Writfold.Core.Catalog.verdict_spec",)),
    Mutant("catalog-ignores-conflict", "catalog.rs",
           '    if !complete || conflict {',
           '    if !complete {',
           ("Writfold.Core.Catalog.verdict_spec",)),
    Mutant("catalog-dirty-as-clean", "catalog.rs",
           '    if changed {\n        return Verdict::Drift;',
           '    if false {\n        return Verdict::Drift;',
           ("Writfold.Core.Catalog.verdict_spec",)),
    # catalog (#211): a plan judges its slots' conflicts, so catalog::plan can be a claim
    Mutant("catalog-plan-ignores-conflict", "catalog.rs",
           '    verdict(complete, conflict, changed)',
           '    verdict(complete, false, changed)',
           ("Writfold.Core.Catalog.plan_spec",)),
    # catalog: the folds see every slot; an invalid plan emits no patch
    Mutant("catalog-conflict-skips-last", "catalog.rs",
           '    while index < slots.len() {\n        if conflicts(',
           '    while index + 1 < slots.len() {\n        if conflicts(',
           ("Writfold.Core.Catalog.any_conflict_loop_spec",)),
    Mutant("catalog-change-skips-last", "catalog.rs",
           '    while index < slots.len() {\n        if changes(',
           '    while index + 1 < slots.len() {\n        if changes(',
           ("Writfold.Core.Catalog.any_change_loop_spec",)),
    Mutant("catalog-invalid-patches", "catalog.rs",
           '        Verdict::Invalid => false,',
           '        Verdict::Invalid => true,',
           ("Writfold.Core.Catalog.patches_spec", "Writfold.Core.Catalog.partial_never_patches",)),
    # handoff (#67): unread evidence is never accepted
    Mutant("checked-ignores-evidence", "handoff.rs",
           "    if !evidence_complete {",
           "    if false {",
           ("Writfold.Core.Handoff.incomplete_evidence_never_accepted", "Writfold.Core.Handoff.accepted_implies_evidence_complete")),
    # step.settled (#79): only a spent loop settles an owing step
    Mutant("settled-ignores-spent", "guard/require.rs",
           "            if spent {",
           "            if false {",
           ("Writfold.Core.Guard.settled_met_iff",)),
    Mutant("settled-always", "guard/require.rs",
           "            if spent {",
           "            if true {",
           ("Writfold.Core.Guard.settled_met_iff",)),
    # step.settled: an unread plan is never settled
    Mutant("settled-ignores-read", "guard/require.rs",
           "        Looked::Failed => Fact::Unknown,\n        Looked::Read => {\n            if spent {",
           "        Looked::Failed => Fact::Met,\n        Looked::Read => {\n            if spent {",
           ("Writfold.Core.Guard.settled_met_iff", "Writfold.Core.Guard.settled_unknown_iff_unread")),
    # loops (#75): the round kernel
    Mutant("round-exit-ignores-min", "plan/round.rs",
           "    if rounds >= b.min && all_met(met) {",
           "    if all_met(met) {",
           ("Writfold.Core.Round.exit_spec",)),
    Mutant("round-again-ignores-max", "plan/round.rs",
           "    if rounds < b.max {\n        return Exit::Again;",
           "    if true {\n        return Exit::Again;",
           ("Writfold.Core.Round.exit_spec",)),
    Mutant("round-again-when-met", "plan/round.rs",
           "        Exit::Met => Err(AgainRefusal::Met),",
           "        Exit::Met => Ok(rounds + 1),",
           ("Writfold.Core.Round.again_spec",)),
    Mutant("round-again-any-step", "plan/round.rs",
           "    if !looped {",
           "    if false {",
           ("Writfold.Core.Round.again_spec",)),
    Mutant("round-advance-skips-gates", "plan/round.rs",
           "        Err(refusal) => Err(Refusal::Plan(refusal)),",
           "        Err(_refusal) => Ok(()),",
           ("Writfold.Core.Round.advance_iff",)),
    Mutant("round-advance-ignores-min", "plan/round.rs",
           "            if rounds < b.min {",
           "            if false {",
           ("Writfold.Core.Round.advance_iff",)),
    Mutant("round-superseded-newest", "plan/round.rs",
           "    place.round < place.rounds",
           "    place.round <= place.rounds",
           ("Writfold.Core.Round.superseded_iff",)),
    Mutant("round-superseded-any-skips-last", "plan/round.rs",
           "    while index < path.len() {",
           "    while index + 1 < path.len() {",
           ("Writfold.Core.Round.superseded_any_loop_spec",)),
    Mutant("round-stale-ignores-superseded", "plan/round.rs",
           "    if superseded {\n        return false;",
           "    if false {\n        return false;",
           ("Writfold.Core.Round.superseded_never_stale",)),
    Mutant("round-over-at-max", "plan/round.rs",
           "    rounds > b.max",
           "    rounds >= b.max",
           ("Writfold.Core.Round.over_iff",)),
    # round: a gate counts as judged only when its verdict says so
    Mutant("round-judged-at-ignores-verdict", "plan/round.rs",
           "    i < judged.len() && judged[i]\n",
           "    i < judged.len()\n",
           ("Writfold.Core.Round.judged_at_spec",)),
    Mutant("round-next-again-before-judge", "plan/round.rs",
           "            if judged_at(judged, i) {",
           "            if true {",
           ("Writfold.Core.Round.owed_or_spec",)),
    # walk (#60): hitting the work limit never certifies completeness
    Mutant("within-ignores-truncation", "walk.rs",
           "    if truncated {\n        return false;\n    }\n    complete(frontier, skipped)",
           "    if truncated && false {\n        return false;\n    }\n    complete(frontier, skipped)",
           ("Writfold.Core.Walk.complete_within_iff", "Writfold.Core.Walk.truncated_never_complete")),
    # graph (#59): every file's change is seen
    Mutant("any-skips-last", "graph.rs",
           "    while index < changed.len() {",
           "    while index + 1 < changed.len() {",
           ("Writfold.Core.Graph.any_loop_spec",)),
    # graph (#65): an affected file is never skipped
    Mutant("plan-skip-ignores-changes", "graph.rs",
           "    if any(affected) {",
           "    if any(affected) && false {",
           ("Writfold.Core.Graph.plan_skip_iff", "Writfold.Core.Graph.plan_delta_iff")),
    # graph (#65): each cause makes a file affected
    Mutant("affected-ignores-dups", "graph.rs",
           "    refs_changed || dup_changed || token_moved",
           "    refs_changed || token_moved",
           ("Writfold.Core.Graph.affected_iff",)),
    Mutant("affected-ignores-tokens", "graph.rs",
           "    refs_changed || dup_changed || token_moved",
           "    refs_changed || dup_changed",
           ("Writfold.Core.Graph.affected_iff",)),
    # publish (#58): drift never authorises a repair
    Mutant("repair-on-drift", "publish.rs",
           "    if found.source_moved || found.live_moved {",
           "    if false {",
           ("Writfold.Core.Publish.repair_replace_iff", "Writfold.Core.Publish.drift_never_replaces")),
    # publish: an equal index is kept
    Mutant("repair-without-mismatch", "publish.rs",
           "    if !found.mismatch {",
           "    if false {",
           ("Writfold.Core.Publish.repair_replace_iff", "Writfold.Core.Publish.equal_keeps")),
    # publish: a rebuild read while the KB moved is not published
    Mutant("derived-ignores-move", "publish.rs",
           "    if source_moved {",
           "    if false {",
           ("Writfold.Core.Publish.derived_replace_iff",)),
    # packet (#109): the cut never overruns the budget
    Mutant("cut-ignores-used", "packet.rs",
           "        if cost > budget - used {",
           "        if cost > budget {",
           ("Writfold.Core.Packet.cut_loop_spec",)),
    # packet: a row that fits exactly is kept
    Mutant("cut-drops-exact-fit", "packet.rs",
           "        if cost > budget - used {",
           "        if cost >= budget - used {",
           ("Writfold.Core.Packet.cut_loop_spec",)),
    # packet: an unreadable input makes the packet partial
    Mutant("packet-complete-ignores-unreadable", "packet.rs",
           "    kept >= required && unreadable == 0 && unread == 0",
           "    kept >= required && unread == 0",
           ("Writfold.Core.Packet.complete_iff",)),
    # account (#181): every left-over member is counted
    Mutant("remainder-skips-last", "account.rs",
           "    while index < members.len() {\n        if left(members[index]) {",
           "    while index + 1 < members.len() {\n        if left(members[index]) {",
           ("Writfold.Core.Account.remainder_loop_spec",)),
    Mutant("declared-out-counts", "account.rs",
           "        Member::Remainder => true,\n        Member::Judged | Member::DeclaredOut => false,",
           "        Member::Remainder | Member::DeclaredOut => true,\n        Member::Judged => false,",
           ("Writfold.Core.Account.left_spec",)),
    # account (#229): a partial universe never says none
    Mutant("search-partial-no", "account.rs",
           "    } else if whole {\n        Fact::Unmet",
           "    } else if whole || !found {\n        Fact::Unmet",
           ("Writfold.Core.Account.search_spec",)),
    # account (#475): a universal word is refuted by one counterexample and holds only over a whole universe
    Mutant("every-partial-met", "account.rs",
           "    } else if whole {\n        Fact::Met",
           "    } else if whole || !counter {\n        Fact::Met",
           ("Writfold.Core.Account.every_spec", "Writfold.Core.Account.every_partial_not_met")),
    Mutant("every-counter-ignored", "account.rs",
           "    if counter {\n        Fact::Unmet",
           "    if counter && whole {\n        Fact::Unmet",
           ("Writfold.Core.Account.every_spec", "Writfold.Core.Account.every_counter_unmet")),
    # account (#221): only a statement about present bytes sets an unread member aside
    Mutant("set-aside-hides-read", "account.rs",
           "    if read {\n        Member::Judged",
           "    if read && !stated {\n        Member::Judged",
           ("Writfold.Core.Account.member_spec",)),
    Mutant("set-aside-other-bytes", "account.rs",
           "    } else if stated && about_present {",
           "    } else if stated {",
           ("Writfold.Core.Account.member_spec",)),
    Mutant("unstated-set-aside", "account.rs",
           "    } else if stated && about_present {",
           "    } else if about_present {",
           ("Writfold.Core.Account.member_spec",)),
    # guard (#229, #186): a session fact needs a witness over a ledger that reads
    Mutant("partial-unmet", "guard/require.rs",
           "        Ledger::Partial => crate::account::search(false, current),",
           "        Ledger::Partial => crate::account::search(true, current),",
           ("Writfold.Core.Guard.saw_fact_spec",)),
    Mutant("unreported-unmet", "guard/require.rs",
           "        Ledger::Unreadable | Ledger::Unreported | Ledger::None => Fact::Unknown,",
           "        Ledger::Unreported => Fact::Unmet,\n        Ledger::Unreadable | Ledger::None => Fact::Unknown,",
           ("Writfold.Core.Guard.saw_fact_spec",)),
    Mutant("stale-meets", "guard/require.rs",
           "        Ledger::Whole => crate::account::search(true, current),",
           "        Ledger::Whole => crate::account::search(true, true),",
           ("Writfold.Core.Guard.saw_fact_spec",)),
    # guard (#229): a rule is left out only on a told answer
    Mutant("skip-on-doubt", "guard.rs",
           "    !(matches!(included, Fact::Unmet) ||",
           "    !(!matches!(included, Fact::Met) ||",
           ("Writfold.Core.Guard.applies_spec",)),
    Mutant("applies-ignores-exclusion", "guard.rs",
           "|| matches!(excluded, Fact::Met))",
           "|| (matches!(excluded, Fact::Met) && false))",
           ("Writfold.Core.Guard.applies_spec",)),
    # packet (#181): a file left unread keeps a packet partial
    Mutant("complete-ignores-unread", "packet.rs",
           "    kept >= required && unreadable == 0 && unread == 0",
           "    kept >= required && unreadable == 0",
           ("Writfold.Core.Packet.complete_iff",)),
    # packet: the left-out required rows are counted
    Mutant("omitted-reads-zero", "packet.rs",
           "    if kept >= required { 0 } else { required - kept }",
           "    if kept >= required { 0 } else { 0 }",
           ("Writfold.Core.Packet.required_omitted_spec",)),
    # prose (#127): an empty rule set is never a pass
    Mutant("prose-no-rules-pass", "prose.rs",
           "    if rules == 0 {\n        return Outcome::Unknown;\n    }",
           "    if rules == 0 {\n        return Outcome::Pass;\n    }",
           ("Writfold.Core.Prose.verdict_spec",)),
    # prose: advice is never counted as blocking
    Mutant("prose-advice-blocks", "prose.rs",
           "            Weight::Advice => {}",
           "            Weight::Advice => count += 1,",
           ("Writfold.Core.Prose.blocking_loop_spec",)),
    # prose: a blocking match fails the check
    Mutant("prose-blocking-ignored", "prose.rs",
           "    if blocking(found) > 0 {",
           "    if blocking(found) > usize::MAX {",
           ("Writfold.Core.Prose.verdict_spec",)),
    # prose: a pass agrees only with no blocking findings
    Mutant("prose-agrees-pass-any", "prose.rs",
           "        Outcome::Pass => blocking == 0,",
           "        Outcome::Pass => true,",
           ("Writfold.Core.Prose.agrees_spec",)),
    # compose (#144): the last required tool is checked too
    Mutant("covers-ignores-last", "compose.rs",
           "    while index < required.len() {",
           "    while index + 1 < required.len() {",
           ("Writfold.Core.Compose.covers_loop_spec",)),
    # compose: a definition of the wrong kind never resolves a reference
    Mutant("closure-wrong-kind-found", "compose.rs",
           "            RefFact::Found => {}\n            RefFact::Missing | RefFact::WrongKind | RefFact::Twice => {",
           "            RefFact::Found | RefFact::WrongKind => {}\n            RefFact::Missing | RefFact::Twice => {",
           ("Writfold.Core.Compose.closure_loop_spec",)),
    # compose: a skill's tools must be granted by the profile
    Mutant("closure-skips-tools", "compose.rs",
           "        Some(tool) => Err(Refusal::Tool(tool)),",
           "        Some(_) => Ok(()),",
           ("Writfold.Core.Compose.closure_loop_spec",)),
    # invoke (#148): a required packet that is not complete is refused
    Mutant("prepare-skips-packet", "invoke.rs",
           "    if facts.packet_required && !facts.packet_complete {\n        return Err(PrepareRefusal::PacketIncomplete);\n    }\n",
           "",
           ("Writfold.Core.Invoke.prepare_check_spec",)),
    # invoke (#147): a skill's plan template must be in the run
    Mutant("prepare-skips-plan", "invoke.rs",
           "    if !facts.plans_in_run {\n        return Err(PrepareRefusal::PlanNotInRun);\n    }\n",
           "",
           ("Writfold.Core.Invoke.prepare_check_spec",)),
    # invoke (#149): the closure as it is now must be the one prepared
    Mutant("bound-ignores-closure", "invoke.rs",
           "        && named.closure_current\n",
           "\n",
           ("Writfold.Core.Invoke.bound_spec",)),
    # invoke (#149): the invocation's step must be the step judged
    Mutant("bound-ignores-step", "invoke.rs",
           "        && named.this_step\n",
           "\n",
           ("Writfold.Core.Invoke.bound_spec",)),
    # invoke (#149): a second report for the invocation fails both
    Mutant("bound-ignores-single", "invoke.rs",
           "        && named.single\n",
           "\n",
           ("Writfold.Core.Invoke.bound_spec",)),
    # invoke (#149): an unreadable record is never a pass
    Mutant("bound-unread-passes", "invoke.rs",
           "        return Outcome::Unknown;",
           "        return Outcome::Pass;",
           ("Writfold.Core.Invoke.bound_spec",)),
    # invoke (#154): a need not met refuses prepare
    Mutant("prepare-skips-needs", "invoke.rs",
           "            Some(index) => Err(PrepareRefusal::Needs(index)),",
           "            Some(_) => Ok(()),",
           ("Writfold.Core.Invoke.prepare_spec",)),
    # invoke (#154): a need that could not be judged is owed
    Mutant("needs-unknown-met", "invoke.rs",
           "            Fact::Met => {}\n            Fact::Unmet | Fact::Unknown => return Some(index),",
           "            Fact::Met | Fact::Unknown => {}\n            Fact::Unmet => return Some(index),",
           ("Writfold.Core.Invoke.first_unmet_loop_spec",)),
    # units (#156): the last member pairs too
    Mutant("pairs-drops-last", "units.rs",
           "        while b < n {",
           "        while b + 1 < n {",
           ("Writfold.Core.Units.pairs_inner_spec",)),
    # units (#156): a member never pairs with itself
    Mutant("pairs-keeps-diagonal", "units.rs",
           "        let mut b = a + 1;",
           "        let mut b = a;",
           ("Writfold.Core.Units.pairs_outer_spec",)),
    # units (#156): an absent universe is never covered
    Mutant("generated-absent-covered", "units.rs",
           "    let universe = present && (count > 0 || allow_empty);",
           "    let universe = count > 0 || allow_empty;",
           ("Writfold.Core.Units.generated_covered_iff",)),
    # units (#156): an empty universe needs allow_empty
    Mutant("generated-empty-covered", "units.rs",
           "    let universe = present && (count > 0 || allow_empty);",
           "    let universe = present;",
           ("Writfold.Core.Units.generated_covered_iff",)),
    # ground (#156): an unready report grounds nothing
    Mutant("delivery-unready-grounds", "ground.rs",
           "    if found && live && ready && bound {",
           "    if found && live && bound {",
           ("Writfold.Core.Ground.of_delivery_grounded_iff",)),
    # ground (#164): a withdrawn report grounds nothing
    Mutant("delivery-withdrawn-grounds", "ground.rs",
           "    if found && live && ready && bound {",
           "    if found && ready && bound {",
           ("Writfold.Core.Ground.of_delivery_grounded_iff",
            "Writfold.Core.Ground.withdrawn_never_grounds")),
    # invoke (#167): --out inside the KB is refused
    Mutant("prepare-skips-out", "invoke.rs",
           "    if !facts.out_outside {\n        return Err(PrepareRefusal::OutInsideKb);\n    }\n",
           "",
           ("Writfold.Core.Invoke.prepare_check_spec",)),
    # invoke (#167): --for an unknown item is refused
    Mutant("prepare-skips-for", "invoke.rs",
           "        ForItem::Unknown => Err(PrepareRefusal::ForUnknown),",
           "        ForItem::Unknown => Ok(()),",
           ("Writfold.Core.Invoke.prepare_check_spec",)),
    # units (#165): an attested scope gate gives no universe
    Mutant("universe-attested-scope", "units.rs",
           "        Grounding::Grounded => {}\n        Grounding::Attested | Grounding::Ungrounded => return Err(Absent::NotChecked),",
           "        Grounding::Grounded | Grounding::Attested => {}\n        Grounding::Ungrounded => return Err(Absent::NotChecked),",
           ("Writfold.Core.Units.universe_first",)),
    # units (#165): a partial manifest gives no universe
    Mutant("universe-partial-present", "units.rs",
           "    if !facts.complete {\n        return Err(Absent::Partial);\n    }\n",
           "",
           ("Writfold.Core.Units.universe_first",)),
    # units (#165): a member outside the scope gives no universe
    Mutant("universe-outside-scope-present", "units.rs",
           "    if !facts.inside {\n        return Err(Absent::OutsideScope);\n    }\n",
           "",
           ("Writfold.Core.Units.universe_first",)),
    # units (#165): over the cap gives no universe
    Mutant("universe-over-cap-present", "units.rs",
           "    if facts.members > MAX_MEMBERS {\n        return Err(Absent::OverCap);\n    }\n",
           "",
           ("Writfold.Core.Units.universe_first",)),
    # units (#166): each of a unit's inputs is consulted
    Mutant("unit-ignores-second", "units.rs",
           "    if !second_same {\n        return Some(Moved::Second);\n    }\n",
           "",
           ("Writfold.Core.Units.unit_first_moved",
            "Writfold.Core.Units.unit_current_iff")),
    Mutant("unit-ignores-seed", "units.rs",
           "    if !seed_same {\n        return Some(Moved::Seed);\n    }\n",
           "",
           ("Writfold.Core.Units.unit_first_moved",
            "Writfold.Core.Units.unit_current_iff")),
    Mutant("unit-ignores-definition", "units.rs",
           "    if !definition_same {\n        return Some(Moved::Definition);\n    }\n",
           "",
           ("Writfold.Core.Units.unit_first_moved",
            "Writfold.Core.Units.unit_current_iff")),
    # target (#179): the resolver never guesses
    Mutant("pin-missing-falls-back", "target.rs",
           "        Pinned::Missing => return Choice::Ambiguous(Why::PinMissing),",
           "        Pinned::Missing => {}",
           ("Writfold.Core.Target.choose_in_spec", "Writfold.Core.Target.pin_decides", "Writfold.Core.Target.pin_decides_in")),
    Mutant("nohead-takes-head", "target.rs",
           "    if headless_at(remotes, level, declared) {\n        return Choice::Ambiguous(Why::NoDefaultBranch);\n    }\n",
           "",
           ("Writfold.Core.Target.choose_in_spec",)),
    Mutant("disagree-takes-first", "target.rs",
           "            false => Choice::Ambiguous(Why::Disagree),",
           "            false => Choice::Remote(i),",
           ("Writfold.Core.Target.choose_in_spec",)),
    Mutant("first-remote-wins", "target.rs",
           "        let r = remotes[i];\n        if rank(r.names, declared) == level {\n            return match",
           "        let r = remotes[i];\n        if rank(r.names, declared) == level || i == 0 {\n            return match",
           ("Writfold.Core.Target.first_at_loop_spec",)),
    Mutant("best-skips-last", "target.rs",
           "    while i < remotes.len() {\n        let level = rank(remotes[i].names, declared);",
           "    while i + 1 < remotes.len() {\n        let level = rank(remotes[i].names, declared);",
           ("Writfold.Core.Target.best_loop_spec",)),
    Mutant("headless-ignores-level", "target.rs",
           "        if rank(r.names, declared) == level && tip_commit(r.tip).is_none() {",
           "        if tip_commit(r.tip).is_none() {",
           ("Writfold.Core.Target.headless_at_loop_spec", "Writfold.Core.Target.headless_at_spec")),
    Mutant("agree-ignores-level", "target.rs",
           "        if rank(r.names, declared) == level && !tip_is(r.tip, k) {",
           "        if !tip_is(r.tip, k) {",
           ("Writfold.Core.Target.agree_at_loop_spec", "Writfold.Core.Target.agree_at_spec")),
    # target (#197): a declared repository is only its declared URL
    Mutant("declared-admits-path", "target.rs",
           "        (Names::Path, false) => 3,",
           "        (Names::Path, _) => 3,",
           ("Writfold.Core.Target.rank_spec",)),
    Mutant("declared-takes-head", "target.rs",
           "            true => Choice::Ambiguous(Why::NoRemoteNames),\n            false => Choice::Head,",
           "            true => Choice::Head,\n            false => Choice::Head,",
           ("Writfold.Core.Target.choose_in_spec",)),
    Mutant("declared-ignores-pin", "target.rs",
           "        Pinned::Missing => return Choice::Ambiguous(Why::PinMissing),",
           "        Pinned::Missing if !declared => return Choice::Ambiguous(Why::PinMissing),\n        Pinned::Missing => {}",
           ("Writfold.Core.Target.choose_in_spec", "Writfold.Core.Target.pin_decides_in")),
    # verdict (#182): bytes a partial clone lacks decide nothing
    Mutant("unfetched-changed", "verdict.rs",
           "        Some(Located::Unfetched) => Verdict::Unverifiable,\n        _ => {",
           "        Some(Located::Unfetched) => Verdict::Changed,\n        _ => {",
           ("Writfold.Core.Verdict.other_blob_spec",)),
    Mutant("unfetched-fresh", "verdict.rs",
           "        Some(Located::Unfetched) => Verdict::Unverifiable,\n        _ => {",
           "        Some(Located::Unfetched) => Verdict::Fresh,\n        _ => {",
           ("Writfold.Core.Verdict.other_blob_spec",)),
    Mutant("unfetched-gone", "verdict.rs",
           "        Absence::Unfetched => Verdict::Unverifiable,",
           "        Absence::Unfetched => Verdict::Gone,",
           ("Writfold.Core.Verdict.missing_spec",)),
    # referent (#196): the boundary only withholds
    Mutant("ambiguous-judged", "referent.rs",
           "    if !resolved {\n        return Verdict::Unverifiable;\n    }\n",
           "",
           ("Writfold.Core.Referent.settle_spec",)),
    Mutant("behind-keeps-gone", "referent.rs",
           "        Verdict::Changed | Verdict::Gone | Verdict::Moved | Verdict::Renamed",
           "        Verdict::Changed | Verdict::Moved | Verdict::Renamed",
           ("Writfold.Core.Referent.settle_spec",)),
    Mutant("behind-drops-fresh", "referent.rs",
           "        Verdict::Changed | Verdict::Gone | Verdict::Moved | Verdict::Renamed",
           "        Verdict::Fresh | Verdict::Changed | Verdict::Gone | Verdict::Moved | Verdict::Renamed",
           ("Writfold.Core.Referent.settle_spec",)),
    Mutant("judge-skips-settle", "referent.rs",
           "    settle(resolved, relation, observed(fact))",
           "    let _ = (resolved, relation);\n    observed(fact)",
           ("Writfold.Core.Referent.judge_spec",)),
    # vale (#131): only the pinned executable's run is read
    Mutant("vale-absent-usable", "vale.rs",
           "        Tool::Absent | Tool::Other => return false,",
           "        Tool::Absent => {}\n        Tool::Other => return false,",
           ("Writfold.Core.Vale.usable_spec",)),
    Mutant("vale-other-version-usable", "vale.rs",
           "        Tool::Absent | Tool::Other => return false,",
           "        Tool::Other => {}\n        Tool::Absent => return false,",
           ("Writfold.Core.Vale.usable_spec",)),
    # vale: exit 2 (a runtime or config error) is never read
    Mutant("vale-exit2-usable", "vale.rs",
           "        Ending::Exited(_) | Ending::Signaled | Ending::TimedOut | Ending::Error => false,",
           "        Ending::Exited(_) => true,\n        Ending::Signaled | Ending::TimedOut | Ending::Error => false,",
           ("Writfold.Core.Vale.usable_spec",)),
    # vale: exit 0 must agree with no error-level alert
    Mutant("vale-exit-disagrees-usable", "vale.rs",
           "        Ending::Exited(0) => ran.errors == 0,",
           "        Ending::Exited(0) => true,",
           ("Writfold.Core.Vale.usable_spec",)),
    # vale: cut-off or unreadable output is never read
    Mutant("vale-cut-usable", "vale.rs",
           "    if !ran.whole {\n        return false;\n    }",
           "    if !ran.whole {\n        return true;\n    }",
           ("Writfold.Core.Vale.usable_spec",)),
    # vale: a silent canary means no rule applied
    Mutant("vale-no-canary-pass", "vale.rs",
           "    if canary == 0 { 0 } else { enabled }",
           "    if canary == 0 { enabled } else { enabled }",
           ("Writfold.Core.Vale.rules_spec",)),
    # vale: with vale_block = "never" nothing blocks
    Mutant("vale-never-blocks", "vale.rs",
           "        BlockFrom::Never => Weight::Advice,",
           "        BlockFrom::Never => Weight::Blocking,",
           ("Writfold.Core.Vale.weigh_spec",)),
    # vale: with vale_block = "warning" a warning blocks
    Mutant("vale-warning-skips", "vale.rs",
           "            Level::Error | Level::Warning => Weight::Blocking,\n            Level::Suggestion => Weight::Advice,",
           "            Level::Error => Weight::Blocking,\n            Level::Warning | Level::Suggestion => Weight::Advice,",
           ("Writfold.Core.Vale.weigh_spec",)),
    # vale: an unreadable run is unknown, never a failure
    Mutant("vale-unusable-fail", "vale.rs",
           "        return Outcome::Unknown;",
           "        return Outcome::Fail;",
           ("Writfold.Core.Vale.settle_spec",)),
    # runs (#98): --open never hides a state outside the vocabulary
    Mutant("other-hidden-by-open", "runs.rs",
           "        State::Other => Shown::Flagged,",
           "        State::Other => {\n            if open_only {\n                Shown::Hidden\n            } else {\n                Shown::Flagged\n            }\n        }",
           ("Writfold.Core.Runs.shown_spec",)),
    # runs: an unrecognized state is flagged, never listed as ordinary
    Mutant("other-listed-plain", "runs.rs",
           "        State::Other => Shown::Flagged,",
           "        State::Other => Shown::Listed,",
           ("Writfold.Core.Runs.shown_spec",)),
    # runs: a run directory without a manifest makes the list partial
    Mutant("complete-ignores-no-manifest", "runs.rs",
           "    unreadable == 0 && no_manifest == 0",
           "    unreadable == 0",
           ("Writfold.Core.Runs.complete_spec",)),
    # passage (#241): an unmet requirement never passes cleanly
    Mutant("pass-ignores-policy", "passage.rs",
           "    } else if !asked || all_met(facts) {",
           "    } else if !asked || all_met(facts) || asked {",
           ("Writfold.Core.Passage.pass_spec",)),
    # passage: the way past needs a reason
    Mutant("past-without-reason", "passage.rs",
           "        if reasoned {",
           "        if reasoned || !reasoned {",
           ("Writfold.Core.Passage.pass_spec",)),
    # passage: the way past never reads as clean
    Mutant("past-reads-clean", "passage.rs",
           "            Passage::OnRecord\n",
           "            Passage::Clean\n",
           ("Writfold.Core.Passage.pass_spec",)),
    # law T over law L's policy (#294): a list that lost facts is never read as a shorter policy
    Mutant("short-is-clean", "passage.rs",
           "        pass(true, &[Fact::Unknown], past, reasoned)",
           "        pass(true, facts, past, reasoned)",
           ("Writfold.Core.Passage.pass_named_spec",)),
    # law T over law L's policy (#294): a named requirement is asked, not exempt
    Mutant("named-is-unasked", "passage.rs",
           "    } else if facts.len() == names {\n        pass(true, facts, past, reasoned)",
           "    } else if facts.len() == names {\n        pass(false, facts, past, reasoned)",
           ("Writfold.Core.Passage.pass_named_spec",)),
    # a gate on a KB record (#295): the same id in other bytes is another subject
    Mutant("record-ignores-digest", "gate.rs",
           "        && crate::bytes::same(recorded_id, id)\n        && crate::bytes::same(recorded_digest, digest)",
           "        && crate::bytes::same(recorded_id, id)",
           ("Writfold.Core.Gate.same_record_spec",)),
    # a gate on a KB record (#295): the same bytes of another record are another subject
    Mutant("record-ignores-id", "gate.rs",
           "        && crate::bytes::same(recorded_id, id)\n        && crate::bytes::same(recorded_digest, digest)",
           "        && crate::bytes::same(recorded_digest, digest)",
           ("Writfold.Core.Gate.same_record_spec",)),
    # a gate on a KB record (#295): a record that could not be read is no subject
    Mutant("record-unread-same", "gate.rs",
           "    !id.is_empty()\n        && !digest.is_empty()\n        && crate::bytes::same",
           "    crate::bytes::same",
           ("Writfold.Core.Gate.same_record_spec",)),
    # a gate on a KB record (#295): bound still needs the run and an intact digest
    Mutant("record-bound-ignores-record", "gate.rs",
           "        same_record(recorded_id, recorded_digest, id, digest),\n        intact,",
           "        true,\n        intact,",
           ("Writfold.Core.Gate.bound_record_spec",)),
    # runs (#241): two open runs with one key are never chosen between
    Mutant("keyed-first-wins", "runs.rs",
           "    } else if open_with_key == 1 {",
           "    } else if open_with_key >= 1 {",
           ("Writfold.Core.Runs.keyed_spec",)),
    # guard (#242): a commit ahead is a witness
    Mutant("ahead-ignored", "guard/require.rs",
           "                if ahead > 0 {",
           "                if ahead > ahead {",
           ("Writfold.Core.Guard.published_spec",)),
    # guard: a branch that tracks nothing is never published
    Mutant("no-upstream-met", "guard/require.rs",
           "            Upstream::Absent => Fact::Unmet,",
           "            Upstream::Absent => Fact::Met,",
           ("Writfold.Core.Guard.published_spec",)),
    # guard: an upstream that cannot be read is never published
    Mutant("unreadable-met", "guard/require.rs",
           "            Upstream::Unreadable => Fact::Unknown,",
           "            Upstream::Unreadable => Fact::Met,",
           ("Writfold.Core.Guard.published_spec",)),
    # delivery (#188, #242): every part must hold the same bytes
    Mutant("parts-any", "delivery/parts.rs",
           "        if !matches!(parts[index], Part::Same) {",
           "        if matches!(parts[index], Part::Differs) && index > index {",
           ("Writfold.Core.Delivery.parts_match_loop_spec",)),
    # delivery: no part is never a match
    Mutant("parts-empty-matches", "delivery/parts.rs",
           "    index > 0\n",
           "    index >= 0\n",
           ("Writfold.Core.Delivery.parts_match_loop_spec",)),
    # inventory (#56): an unreadable root is never readable
    Mutant("readable-all", "inventory.rs",
           "    !matches!(root, Root::Unreadable)",
           "    true",
           ("Writfold.Core.Inventory.readable_spec",)),
    # inventory: an unreadable root makes it incomplete
    Mutant("complete-skips-check", "inventory.rs",
           "        if !readable(&roots[index]) {\n            return false;",
           "        if false {\n            return false;",
           ("Writfold.Core.Inventory.complete_loop_spec",)),
    # inventory: each unreadable root counts as one problem
    Mutant("unreadable-never-counts", "inventory.rs",
           "            count += 1;",
           "            count += 0;",
           ("Writfold.Core.Inventory.unreadable_loop_spec",)),
    # inventory: an incomplete inventory never gives clean planned lines
    Mutant("over-drops-complete", "inventory.rs",
           "    complete && lines_clean(summary, listed, valid)",
           "    lines_clean(summary, listed, valid)",
           ("Writfold.Core.Inventory.lines_clean_over_iff", "Writfold.Core.Inventory.lines_clean_over_incomplete")),
    # inventory: every judged gate must be met
    Mutant("all-true-skips-last", "inventory.rs",
           "    while index < met.len() {",
           "    while index + 1 < met.len() {",
           ("Writfold.Core.Inventory.all_true_loop_spec",)),
    # inventory: no gate judged is never clean
    Mutant("unplanned-empty-clean", "inventory.rs",
           "    complete && !met.is_empty() && all_true(met) && valid",
           "    complete && all_true(met) && valid",
           ("Writfold.Core.Inventory.unplanned_clean_iff",)),
    # handoff (#57): evidence under another definition is never a pass
    Mutant("item-ignores-approved", "handoff.rs",
           "    if !item.approved {",
           "    if false {",
           ("Writfold.Core.Handoff.item_spec",)),
    # handoff: every required gate is examined
    Mutant("first-failing-skips-last", "handoff.rs",
           "    while at < items.len() {",
           "    while at + 1 < items.len() {",
           ("Writfold.Core.Handoff.first_failing_loop_spec",)),
    # handoff: an empty required set is refused
    Mutant("strict-empty-ok", "handoff.rs",
           "    if items.is_empty() {",
           "    if false {",
           ("Writfold.Core.Handoff.strict_spec",)),
    # identity is byte-exact: ignoring the last byte is a different identity
    Mutant("same-ignores-last-byte", "bytes.rs",
           "    while i < left.len() {\n        if left[i] != right[i] {",
           "    while i + 1 < left.len() {\n        if left[i] != right[i] {",
           ("Writfold.Core.same_loop_spec",)),
    # run graph: a skipped step is closed, so it is never current
    Mutant("closed-ignores-skip", "plan.rs",
           "    node.done || node.skipped",
           "    node.done",
           ("Writfold.Core.Plan.closed_spec",)),
    # run graph: the current step is the least open one, not the last step
    Mutant("current-returns-last", "plan.rs",
           "        if !closed(&nodes[index]) {\n            return Some(index);",
           "        if !closed(&nodes[index]) {\n            return Some(nodes.len() - 1);",
           ("Writfold.Core.Plan.current_loop_spec",)),
    # run graph: the first owed gate is the first one not met
    Mutant("first-owed-inverted", "plan.rs",
           "        if !met[index] {",
           "        if met[index] {",
           ("Writfold.Core.Plan.first_owed_loop_spec",)),
    # run graph: only the current step may be recorded as done
    Mutant("advance-without-current-check", "plan.rs",
           "    if now != at {\n        return Err(Refusal::NotCurrent(now));",
           "    if false {\n        return Err(Refusal::NotCurrent(now));",
           ("Writfold.Core.Plan.advance_check_spec",)),
    # run graph: every gate of the step must be met
    Mutant("advance-ignores-gates", "plan.rs",
           "        Some(gate) => Err(Refusal::Owed(gate)),",
           "        Some(_) => Ok(()),",
           ("Writfold.Core.Plan.advance_check_spec",)),
    # run graph: a stale step is a done step with an owed gate
    Mutant("stale-ignores-done", "plan.rs",
           "    node.done && first_owed(met).is_some()",
           "    !node.skipped && first_owed(met).is_some()",
           ("Writfold.Core.Plan.stale_spec",)),
    # splice: the new steps go before the current step, not after it
    Mutant("splice-inserts-after-current", "plan.rs",
           "    while index < nodes.len() && index < at {",
           "    while index < nodes.len() && index <= at {",
           ("Writfold.Core.Plan.splice_loop0_spec",)),
    # splice: the new steps are open
    Mutant("splice-new-steps-done", "plan.rs",
           "            done: false,\n            skipped: false,",
           "            done: true,\n            skipped: false,",
           ("Writfold.Core.Plan.splice_loop1_spec",)),
    # splice: every existing step is kept, the last one included
    Mutant("splice-drops-last-step", "plan.rs",
           "    while index < nodes.len() {\n        out.push(Node {",
           "    while index + 1 < nodes.len() {\n        out.push(Node {",
           ("Writfold.Core.Plan.splice_loop2_spec",)),
    # splice: idempotent on the template key
    Mutant("splice-ignores-key", "plan.rs",
           "    if contains(spliced, key) {",
           "    if false {",
           ("Writfold.Core.Plan.splice_check_spec",)),
    # splice: depth is bounded by MAX_DEPTH
    Mutant("splice-depth-off-by-one", "plan.rs",
           "    if depth > MAX_DEPTH {",
           "    if depth > MAX_DEPTH + 1 {",
           ("Writfold.Core.Plan.splice_check_spec",)),
    # splice: the last key spliced counts too
    Mutant("contains-misses-last", "plan.rs",
           "    while index < keys.len() {",
           "    while index + 1 < keys.len() {",
           ("Writfold.Core.Plan.contains_loop_spec",)),
    # splice: an empty plan takes a root splice at 0
    Mutant("splice-check-refuses-empty", "plan.rs",
           "    if nodes.is_empty() {\n        return Ok(Spliced::Insert(0));",
           "    if nodes.is_empty() {\n        return Err(SpliceRefusal::Complete);",
           ("Writfold.Core.Plan.splice_check_spec",)),
    # splice: a complete plan has no current step to splice under
    Mutant("splice-check-admits-complete", "plan.rs",
           "        None => Err(SpliceRefusal::Complete),\n        Some(at) => Ok(Spliced::Insert(at)),",
           "        None => Ok(Spliced::Insert(0)),\n        Some(at) => Ok(Spliced::Insert(at)),",
           ("Writfold.Core.Plan.splice_check_spec",)),
    # gate: a subject that moved while the command ran is never a pass
    Mutant("outcome-ignores-moved", "gate.rs",
           "    if subject_moved || !answered {\n        return Outcome::Unknown;",
           "    if !answered {\n        return Outcome::Unknown;",
           ("Writfold.Core.Gate.outcome_spec",)),
    # gate (#236): a listed exit status is not the check's answer
    Mutant("answered-ignores-list", "gate.rs",
           "        if unknown_exit[at] == code {\n            return false;",
           "        if unknown_exit[at] == code && false {\n            return false;",
           ("Writfold.Core.Gate.answered_loop_spec", "Writfold.Core.Gate.answered_spec")),
    # gate (#236): only the listed statuses withhold
    Mutant("answered-any-listed", "gate.rs",
           "        if unknown_exit[at] == code {\n            return false;",
           "        if unknown_exit[at] == code || true {\n            return false;",
           ("Writfold.Core.Gate.answered_loop_spec", "Writfold.Core.Gate.answered_spec")),
    # gate (#236): an ending that is not the check's answer is unknown
    Mutant("outcome-ignores-answered", "gate.rs",
           "    if subject_moved || !answered {\n        return Outcome::Unknown;",
           "    if subject_moved {\n        return Outcome::Unknown;",
           ("Writfold.Core.Gate.outcome_spec",)),
    # gate (#236): outcome_kept passes answered on
    Mutant("kept-ignores-answered", "gate.rs",
           "    let o = outcome(ending, subject_moved, answered);",
           "    let o = outcome(ending, subject_moved, true);",
           ("Writfold.Core.Gate.outcome_kept_spec",)),
    # ground (#236): a file that is not here is never moved
    Mutant("absent-reads-moved", "ground.rs",
           "    if !present {\n        Cited::NotHere",
           "    if !present {\n        Cited::Moved",
           ("Writfold.Core.Ground.cited_spec",)),
    # ground (#236): a file that is not here never stands
    Mutant("absent-stands", "ground.rs",
           "    if !present {\n        Cited::NotHere",
           "    if !present {\n        Cited::Stands",
           ("Writfold.Core.Ground.cited_spec",)),
    # gate: only exit status 0 passes
    Mutant("outcome-any-exit-passes", "gate.rs",
           "        Ending::Exited(0) => Outcome::Pass,",
           "        Ending::Exited(_) => Outcome::Pass,",
           ("Writfold.Core.Gate.outcome_spec",)),
    # gate: another exit status is a failure, not unknown
    Mutant("outcome-nonzero-unknown", "gate.rs",
           "        Ending::Exited(_) => Outcome::Fail,",
           "        Ending::Exited(_) => Outcome::Unknown,",
           ("Writfold.Core.Gate.outcome_spec",)),
    # gate (#121): missing retained evidence never passes
    Mutant("kept-missing-passes", "gate.rs",
           "            Outcome::Pass => Outcome::Unknown,",
           "            Outcome::Pass => Outcome::Pass,",
           ("Writfold.Core.Gate.outcome_kept_spec",)),
    # gate: keeping every file changes nothing
    Mutant("kept-all-unknown", "gate.rs",
           "        Kept::Nothing | Kept::All => o,",
           "        Kept::Nothing => o,\n        Kept::All => Outcome::Unknown,",
           ("Writfold.Core.Gate.outcome_kept_spec",)),
    # gate: missing evidence leaves a failure a failure
    Mutant("kept-fail-unknown", "gate.rs",
           "            Outcome::Fail => Outcome::Fail,",
           "            Outcome::Fail => Outcome::Unknown,",
           ("Writfold.Core.Gate.outcome_kept_spec",)),
    # gate: a receipt about other bytes in scope never decides the state
    # (the comparison moved into `gate::current`, which `state` calls)
    Mutant("state-ignores-scope", "gate.rs",
           "    evidence.bound && evidence.same_definition && evidence.same_scope",
           "    evidence.bound && evidence.same_definition",
           ("Writfold.Core.Gate.current_spec",)),
    # gate: a receipt about another definition never decides the state
    Mutant("state-ignores-definition", "gate.rs",
           "    evidence.bound && evidence.same_definition && evidence.same_scope",
           "    evidence.bound && evidence.same_scope",
           ("Writfold.Core.Gate.current_spec",)),
    # gate: a receipt from another run or subject, or broken, counts as absent
    Mutant("state-ignores-bound", "gate.rs",
           "        if current(&evidence) {",
           "        if evidence.same_definition && evidence.same_scope {",
           ("Writfold.Core.Gate.state_loop_spec",)),
    # gate: a decision needs a bound receipt (the comparison itself)
    Mutant("current-ignores-bound", "gate.rs",
           "    evidence.bound && evidence.same_definition && evidence.same_scope",
           "    evidence.same_definition && evidence.same_scope",
           ("Writfold.Core.Gate.current_spec",)),
    # gate: with no current receipt, only a bound one makes the gate stale
    Mutant("stale-from-unbound", "gate.rs",
           "        if receipts[index].bound {",
           "        if true {",
           ("Writfold.Core.Gate.newest_bound_loop_spec", "Writfold.Core.Gate.newest_bound_spec")),
    # gate: bound needs this run, this subject and an intact digest
    Mutant("bound-ignores-subject", "gate.rs",
           "    same_run && same_subject && intact",
           "    same_run && intact",
           ("Writfold.Core.Gate.bound_spec",)),
    # gate: a statement from another run or subject never stands
    Mutant("stands-ignores-bound", "gate.rs",
           "    if !said.bound {\n        return false;",
           "    if false {\n        return false;",
           ("Writfold.Core.Gate.stands_spec",)),
    # gate: an unbound attestation is not "some attestation"
    Mutant("attests-ignores-bound", "gate.rs",
           "    said.attested && said.bound",
           "    said.attested",
           ("Writfold.Core.Gate.attests_spec",)),
    # gate: the newest receipt about the current subject decides, not the oldest
    Mutant("state-oldest-first", "gate.rs",
           "    let mut index = receipts.len();\n    while index > 0 {\n        index -= 1;\n        let evidence = receipts[index];",
           "    let mut index = 0;\n    while index < receipts.len() {\n        let evidence = receipts[index];\n        index += 1;",
           ("Writfold.Core.Gate.state_loop_spec", "Writfold.Core.Gate.state_spec")),
    # gate: a failed receipt is a failure
    Mutant("state-failed-satisfies", "gate.rs",
           "                Outcome::Fail => State::Failed,",
           "                Outcome::Fail => State::Satisfied,",
           ("Writfold.Core.Gate.state_loop_spec",)),
    # gate: an attested-class obligation has no checked state to stand on
    Mutant("attested-class-stands-on-check", "gate.rs",
           "        (true, false) => Standing::Checked(State::Open),",
           "        (true, false) => Standing::Checked(state),",
           ("Writfold.Core.Gate.standing_spec",)),
    # gate: a waiver is never a passing check
    Mutant("waiver-satisfies", "gate.rs",
           "        return Standing::Waived;",
           "        return Standing::Checked(State::Satisfied);",
           ("Writfold.Core.Gate.standing_spec",)),
    # gate: an attestation is never a passing check
    Mutant("attestation-satisfies", "gate.rs",
           "            return Standing::Attested;",
           "            return Standing::Checked(State::Satisfied);",
           ("Writfold.Core.Gate.standing_spec",)),
    # gate: a stale obligation is owed
    Mutant("met-counts-stale", "gate.rs",
           "Standing::Checked(State::Open | State::Stale | State::Failed | State::Unknown)",
           "Standing::Checked(State::Open | State::Failed | State::Unknown)",
           ("Writfold.Core.Gate.met_spec",)),
    # about the present: the recorded definition must be the present one
    Mutant("about-ignores-definition", "gate.rs",
           "    crate::bytes::same(recorded_definition, definition)\n        && crate::bytes::same(recorded_content, content)",
           "    crate::bytes::same(recorded_content, content)",
           ("Writfold.Core.Gate.about_spec",)),
    # a receipt under another definition is not the same definition
    Mutant("evidence-ignores-definition", "gate.rs",
           "        same_definition: crate::bytes::same(&receipt.definition, definition),",
           "        same_definition: true,",
           ("Writfold.Core.Gate.evidence_spec",)),
    # a receipt about other bytes is not about the present content
    Mutant("evidence-ignores-content", "gate.rs",
           "        same_scope: !content.is_empty() && crate::bytes::same(&receipt.content, content),",
           "        same_scope: !content.is_empty(),",
           ("Writfold.Core.Gate.evidence_spec",)),
    # empty present content (unreadable) is never the same content
    Mutant("evidence-accepts-empty-content", "gate.rs",
           "        same_scope: !content.is_empty() && crate::bytes::same(&receipt.content, content),",
           "        same_scope: crate::bytes::same(&receipt.content, content),",
           ("Writfold.Core.Gate.evidence_spec",)),
    # every receipt is judged, the newest included
    Mutant("judge-drops-newest", "gate.rs",
           "    while index < receipts.len() {\n        all.push(",
           "    while index + 1 < receipts.len() {\n        all.push(",
           ("Writfold.Core.Gate.judge_loop_spec",)),
    # an attestation is never a waiver, and a waiver never an attestation
    Mutant("stands-ignores-kind", "gate.rs",
           "    if said.attested != attested {",
           "    if false {",
           ("Writfold.Core.Gate.stands_spec",)),
    # a waiver about other bytes does not stand
    Mutant("statements-counts-moved-waiver", "gate.rs",
           "        if stands(&said[index], false, definition, content) {",
           "        if !said[index].attested {",
           ("Writfold.Core.Gate.statements_loop_spec",)),
    # a gate with no usable definition is never met
    Mutant("advance-undefined-met", "plan.rs",
           "        GateFact::Undefined => false,",
           "        GateFact::Undefined => true,",
           ("Writfold.Core.Plan.fact_met_spec",)),
    # every gate of the step is judged, the last included
    Mutant("met-all-drops-last", "plan.rs",
           "    while index < gates.len() {\n        met.push(",
           "    while index + 1 < gates.len() {\n        met.push(",
           ("Writfold.Core.Plan.met_all_loop_spec",)),
    # a step with no gates owes nothing
    Mutant("advance-refuses-no-gates", "plan.rs",
           "    advance_check(nodes, at, &met_all(gates))",
           "    if gates.is_empty() {\n        return Err(Refusal::Owed(0));\n    }\n    advance_check(nodes, at, &met_all(gates))",
           ("Writfold.Core.Plan.advance_facts_spec", "Writfold.Core.Plan.advance_facts_ok_iff")),
    # checklist: a supported row covers only when it cites something
    Mutant("item-accepts-no-evidence", "checklist.rs",
           "            if row.evidence > 0 && row.grounded {\n                Item::Supported",
           "            if row.grounded {\n                Item::Supported",
           ("Writfold.Core.Checklist.item_spec",)),
    # checklist: a supported row covers only while its evidence is grounded
    Mutant("item-accepts-ungrounded", "checklist.rs",
           "            if row.evidence > 0 && row.grounded {\n                Item::Supported",
           "            if row.evidence > 0 {\n                Item::Supported",
           ("Writfold.Core.Checklist.item_spec",)),
    # checklist: a row about other content or another definition is stale
    Mutant("item-accepts-not-current", "checklist.rs",
           "    if !row.current {\n        return Item::Stale;",
           "    if false {\n        return Item::Stale;",
           ("Writfold.Core.Checklist.item_spec", "Writfold.Core.Checklist.item_none_found_iff")),
    # checklist: an unsupported item is not covered
    Mutant("covered-counts-unsupported", "checklist.rs",
           "        Item::Open | Item::Unsupported | Item::Stale => false,",
           "        Item::Unsupported => true,\n        Item::Open | Item::Stale => false,",
           ("Writfold.Core.Checklist.covered_under_spec",)),
    # checklist: not-applicable covers only where the policy accepts it
    Mutant("covered-ignores-na", "checklist.rs",
           "        Item::NotApplicable => na,",
           "        Item::NotApplicable => true,",
           ("Writfold.Core.Checklist.covered_under_spec",)),
    # checklist: none-found covers only where the policy accepts it
    Mutant("covered-none-found-without-policy", "checklist.rs",
           "        Item::NoneFound => none,",
           "        Item::NoneFound => true,",
           ("Writfold.Core.Checklist.covered_under_spec",)),
    # checklist: none-found needs at least one cited look
    Mutant("item-none-found-no-evidence", "checklist.rs",
           "            if row.evidence > 0 && row.grounded {\n                Item::NoneFound",
           "            if row.grounded {\n                Item::NoneFound",
           ("Writfold.Core.Checklist.item_spec", "Writfold.Core.Checklist.item_none_found_iff")),
    # checklist: only required items are owed
    # (`rollup_under` reads `required` through `owes`)
    # checklist (#211): covered only when nothing required is owed
    Mutant("rollup-covered-always", "checklist.rs",
           "        covered: first.is_none(),",
           "        covered: true,",
           ("Writfold.Core.Checklist.rollup_under_spec",)),
    # checklist: a stale checklist reports stale, never open
    Mutant("state-hides-stale", "checklist.rs",
           "        State::Stale",
           "        State::Open",
           ("Writfold.Core.Checklist.state_spec",)),
    Mutant("rollup-ignores-required", "checklist.rs",
           "    entry.required && !covered_under(entry.item, entry.na, entry.none, entry.unsnapped)",
           "    !covered_under(entry.item, entry.na, entry.none, entry.unsnapped)",
           ("Writfold.Core.Checklist.owes_spec",)),
    # checklist: every entry is looked at, the last included
    Mutant("first-owed-skips-last", "checklist.rs",
           "    while index < entries.len() {\n        if owes(",
           "    while index + 1 < entries.len() {\n        if owes(",
           ("Writfold.Core.Checklist.first_owed_loop_spec",)),
    # checklist: an optional stale item does not make the checklist stale
    Mutant("stale-ignores-required", "checklist.rs",
           "    entry.required && matches!(entry.item, Item::Stale)",
           "    matches!(entry.item, Item::Stale)",
           ("Writfold.Core.Checklist.stale_spec",)),
    # checklist: a stale checklist is not attested
    Mutant("checklist-attested-when-stale", "checklist.rs",
           "        attested_current: rollup.covered,",
           "        attested_current: rollup.covered || rollup.stale,",
           ("Writfold.Core.Checklist.standing_spec",)),
    # delivery: an empty set of obligations is not met
    Mutant("delivery-empty-met", "delivery.rs",
           "    if owed.is_empty() {\n        return Standing::Checked(State::Open);",
           "    if owed.is_empty() {\n        return Standing::Checked(State::Satisfied);",
           ("Writfold.Core.Delivery.standing_spec",)),
    # delivery: a waived obligation is never read as a passing check
    Mutant("delivery-waived-satisfied", "delivery.rs",
           "    if waived {\n        Standing::Waived",
           "    if false {\n        Standing::Waived",
           ("Writfold.Core.Delivery.standing_loop_spec",)),
    # delivery: an unmet obligation stops the delivery
    Mutant("delivery-unmet-ignored", "delivery.rs",
           "    !crate::policy::met(owed.standing, &owed.accept)",
           "    false",
           ("Writfold.Core.Delivery.unmet_spec",)),
    # delivery: a bound candidate ends the scan (continuing past it is the
    # rule before 17 November 2026, under which an abandoned draft met a step)
    Mutant("deciding-ignores-bound", "delivery.rs",
           "        if is_bound(&places[index]) {\n            return None;",
           "        if false {\n            return None;",
           ("Writfold.Core.Delivery.deciding_loop_spec",)),
    # delivery: the scan runs from the newest candidate, not the oldest
    Mutant("deciding-first-unbound", "delivery.rs",
           "    let mut index = places.len();\n    while index > 0 {\n        index -= 1;\n        if is_open(&places[index]) {\n            return Some(index);",
           "    let mut index = 0;\n    while index < places.len() {\n        index += 1;\n        if is_open(&places[index - 1]) {\n            return Some(index - 1);",
           ("Writfold.Core.Delivery.deciding_loop_spec", "Writfold.Core.Delivery.deciding_spec")),
    # delivery: a mode that declares nothing is never ready
    Mutant("ready-accepts-empty", "delivery.rs",
           "    if owed.is_empty() {\n        return false;",
           "    if owed.is_empty() {\n        return true;",
           ("Writfold.Core.Delivery.ready_iff",)),
    # delivery: a passed check whose cited evidence moved is stale
    Mutant("rechecked-keeps-satisfied", "delivery.rs",
           "    if matches!(checked, State::Satisfied) && moved > 0 {",
           "    if false {",
           ("Writfold.Core.Delivery.rechecked_spec",)),
    # delivery guard: unread bytes under a listed command need a live candidate
    Mutant("guard-allows-no-candidate", "delivery.rs",
           "        index += 1;\n    }\n    live\n}",
           "        index += 1;\n    }\n    true\n}",
           ("Writfold.Core.Delivery.guard_all_loop_spec",)),
    # delivery guard: known bytes pass only when a postable candidate holds them
    Mutant("guard-known-any-ready", "delivery.rs",
           "        Body::Known => guard_any(seen),",
           "        Body::Known => guard_any(seen) || guard_all(seen),",
           ("Writfold.Core.Delivery.guard_allow_iff",)),
    # guard: an unknown fact is never met
    Mutant("all-met-accepts-unknown", "guard.rs",
           "    matches!(fact, Fact::Met)",
           "    !matches!(fact, Fact::Unmet)",
           ("Writfold.Core.Guard.met_spec",)),
    # guard: every requirement is looked at, the last included
    Mutant("all-met-skips-last", "guard.rs",
           "    while i < facts.len() {\n        if !met(",
           "    while i + 1 < facts.len() {\n        if !met(",
           ("Writfold.Core.Guard.all_met_loop_spec",)),
    # guard: a matched rule passes only when every requirement is met
    Mutant("decide-ignores-facts", "guard.rs",
           "    verdict(all_met(facts), action)",
           "    verdict(true, action)",
           ("Writfold.Core.Guard.decide_spec",)),
    # guard: a deny rule denies
    Mutant("verdict-deny-asks", "guard.rs",
           "        Action::Deny => Decision::Deny,\n        Action::Ask => Decision::Ask,\n    }\n}\n\n/// `Pass` iff",
           "        Action::Deny => Decision::Ask,\n        Action::Ask => Decision::Ask,\n    }\n}\n\n/// `Pass` iff",
           ("Writfold.Core.Guard.verdict_spec",)),
    # guard: a denial wins over a question
    Mutant("combine-ask-over-deny", "guard.rs",
           "    if matches!(a, Decision::Deny) || matches!(b, Decision::Deny) {\n        return Decision::Deny;\n    }\n    if matches!(a, Decision::Ask) || matches!(b, Decision::Ask) {\n        return Decision::Ask;\n    }",
           "    if matches!(a, Decision::Ask) || matches!(b, Decision::Ask) {\n        return Decision::Ask;\n    }\n    if matches!(a, Decision::Deny) || matches!(b, Decision::Deny) {\n        return Decision::Deny;\n    }",
           ("Writfold.Core.Guard.combine_spec",)),
    # guard: an audit rule never decides the call
    Mutant("effect-enforces-audit", "guard.rs",
           "        Mode::Audit => Decision::Pass,",
           "        Mode::Audit => decided,",
           ("Writfold.Core.Guard.effect_spec",)),
    # guard: gates.met is not met by an empty set
    Mutant("gates-fact-met-on-nothing", "guard.rs",
           "    if owed > 0 && unmet == 0 && invalid == 0 {",
           "    if unmet == 0 && invalid == 0 {",
           ("Writfold.Core.Guard.gates_fact_met_iff",)),
    # guard: an invalid receipt or definition keeps gates.met unmet
    Mutant("gates-fact-ignores-invalid", "guard.rs",
           "    if owed > 0 && unmet == 0 && invalid == 0 {",
           "    if owed > 0 && unmet == 0 {",
           ("Writfold.Core.Guard.gates_fact_met_iff",)),
    # guard: the Stop nudge never fires while a stop hook is continuing
    Mutant("nudge-while-active", "guard.rs",
           "    !stop_hook_active && !already_nudged && !all_met(facts)",
           "    !already_nudged && !all_met(facts)",
           ("Writfold.Core.Guard.nudge_spec",)),
    # guard: a turn rule is not held back by the session flag
    Mutant("nudge-with-ignores-repeat", "guard.rs",
           "        already_nudged && matches!(repeat, Repeat::Session),",
           "        already_nudged,",
           ("Writfold.Core.Guard.nudge_with_iff",)),
    # guard: every matched rule counts, the last included
    Mutant("decide-all-drops-last", "guard/call.rs",
           "    while index < rules.len() {\n        decided = combine",
           "    while index + 1 < rules.len() {\n        decided = combine",
           ("Writfold.Core.Guard.decide_all_loop_spec",)),
    # guard: a pass on a waiver is logged
    Mutant("logged-drops-waiver", "guard/call.rs",
           "    matches!(mode, Mode::Audit) || !matches!(decided, Decision::Pass) || waived",
           "    matches!(mode, Mode::Audit) || !matches!(decided, Decision::Pass)",
           ("Writfold.Core.Guard.logged_iff",)),
    # guard: run.current needs an open run
    Mutant("run-current-closed", "guard/require.rs",
           "    if found && open {",
           "    if found {",
           ("Writfold.Core.Guard.run_current_met_iff",)),
    # guard: step.met is never met when the plan could not be read
    Mutant("step-fact-met-unread", "guard/require.rs",
           "owed: usize) -> Fact {\n    match read {\n        Looked::No => Fact::Unmet,\n        Looked::Failed => Fact::Unknown,",
           "owed: usize) -> Fact {\n    match read {\n        Looked::No => Fact::Unmet,\n        Looked::Failed => Fact::Met,",
           ("Writfold.Core.Guard.step_fact_met_iff", "Writfold.Core.Guard.step_fact_unknown_iff")),
    # guard: an undefined gate is never met
    Mutant("gate-fact-undefined-met", "guard/require.rs",
           "            if defined && met {",
           "            if met {",
           ("Writfold.Core.Guard.gate_fact_met_iff",)),
    # guard: gates that could not be judged are unknown
    Mutant("gates-read-unread-counts", "guard/require.rs",
           "        Looked::No | Looked::Failed => Fact::Unknown,\n        Looked::Read => super::gates_fact(owed, unmet, invalid),",
           "        Looked::No => Fact::Unknown,\n        Looked::Failed | Looked::Read => super::gates_fact(owed, unmet, invalid),",
           ("Writfold.Core.Guard.gates_read_met_iff",)),
    # grounding: a waiver is never evidence
    Mutant("waiver-grounds", "ground.rs",
           "        Standing::Checked(_) | Standing::Waived => Grounding::Ungrounded,",
           "        Standing::Checked(_) => Grounding::Ungrounded,\n        Standing::Waived => Grounding::Grounded,",
           # `units::universe` grounds its scope gate through `of_gate` (#165).
           ("Writfold.Core.Ground.of_gate_spec",
            "Writfold.Core.Units.universe_first")),
    # grounding: a reference to no gate grounds nothing
    Mutant("of-gate-ignores-found", "ground.rs",
           "    if !found {\n        return Grounding::Ungrounded;",
           "    if false {\n        return Grounding::Ungrounded;",
           ("Writfold.Core.Ground.of_gate_spec",)),
    # grounding: a receipt about other content does not ground
    Mutant("receipt-ignores-content", "ground.rs",
           "        && facts.same_content\n",
           "",
           ("Writfold.Core.Ground.of_receipt_grounded_iff",)),
    # grounding: a receipt grounds only while its gate stands met
    Mutant("receipt-ignores-gate-met", "ground.rs",
           "        && facts.gate_met\n",
           "\n",
           ("Writfold.Core.Ground.of_receipt_grounded_iff",)),
    # A gate pass now cannot renew the individual filing (#433).
    Mutant("citation-ignores-time", "receipt.rs",
           "Pin::Moved | Pin::Aged | Pin::Unreadable => Grounding::Ungrounded,",
           "Pin::Moved | Pin::Aged | Pin::Unreadable => ground::of_receipt(facts),",
           ("Writfold.Core.Ground.ground_receipt_exact",)),
    Mutant("citation-borrows-now", "receipt.rs",
           "let own = receipt_time(time.required, time.life, time.recorded, time.now);",
           "let own = receipt_time(time.required, time.life, time.now, time.now);",
           ("Writfold.Core.Ground.ground_receipt_exact",)),
    Mutant("citation-accepts-failure", "ground.rs",
           "        && facts.passed\n", "",
           ("Writfold.Core.Ground.of_receipt_grounded_iff",)),
    # grounding: a token grounds only as exactly one citation
    Mutant("token-many-grounds", "ground.rs",
           "    if count == 1 && not_fresh == 0 {",
           "    if count > 0 && not_fresh == 0 {",
           ("Writfold.Core.Ground.of_token_grounded_iff",)),
    # grounding: an observation with no citation grounds nothing
    Mutant("observation-no-citation-grounds", "ground.rs",
           "    if grounds(status, count > 0 && not_fresh == 0) {",
           "    if grounds(status, not_fresh == 0) {",
           ("Writfold.Core.Ground.of_observation_grounded_iff",)),
    # grounding: only the current attestation is attested
    Mutant("statement-not-current-attested", "ground.rs",
           "    if current_attestation {",
           "    if true {",
           ("Writfold.Core.Ground.of_statement_spec",)),
    # grounding: a changed standing word is a moved reference
    Mutant("moved-ignores-word", "ground.rs",
           "    matches!(now, Grounding::Ungrounded) || !same_word",
           "    matches!(now, Grounding::Ungrounded)",
           ("Writfold.Core.Ground.moved_iff", "Writfold.Core.Ground.cited_spec")),
    # observations: a partial look never grounds
    Mutant("observation-partial-grounds", "observe.rs",
           "        Status::Ok => cites_fresh,\n        Status::Partial\n        | Status::NoData",
           "        Status::Ok | Status::Partial => cites_fresh,\n        Status::NoData",
           ("Writfold.Core.Ground.grounds_iff",)),
    # observations: a partial look embeds its citation
    Mutant("embeds-drops-partial", "observe.rs",
           "        Status::Ok | Status::Partial => true,",
           "        Status::Ok => true,\n        Status::Partial => false,",
           ("Writfold.Core.Ground.embeds_iff",)),
    # plan: a step locked by the run's pinned policy cannot be skipped
    Mutant("skip-without-lock", "plan.rs",
           "    if locked {\n        return Err(SkipRefusal::Locked);",
           "    if false {\n        return Err(SkipRefusal::Locked);",
           ("Writfold.Core.Plan.skip_check_spec",)),
    # plan: a skip record of a locked step never closes it
    Mutant("skipped-ignores-lock", "plan.rs",
           "    recorded && !locked",
           "    recorded",
           ("Writfold.Core.Plan.skipped_spec", "Writfold.Core.Plan.locked_skip_never_closes")),
    # plan: the last step closes only with every required template present
    Mutant("close-check-ignores-present", "plan.rs",
           "    first_owed(present)\n}",
           "    None\n}",
           ("Writfold.Core.Plan.close_check_spec",)),
    # plan: a gate is judged under its own policy
    Mutant("fact-met-ignores-policy", "plan.rs",
           "        GateFact::Stands(standing, accept) => crate::policy::met(*standing, accept),",
           "        GateFact::Stands(standing, _) => standing.met(),",
           ("Writfold.Core.Plan.fact_met_spec",)),
    # policy: a gate that rejects waivers is never met by one
    Mutant("met-ignores-waived", "policy.rs",
           "        Standing::Waived => accept.waived,",
           "        Standing::Waived => true,",
           ("Writfold.Core.Policy.met_spec",)),
    # policy: a policy without accept is exactly today's rule
    Mutant("met-default-counts-stale", "policy.rs",
           "        Standing::Checked(state) => matches!(state, State::Satisfied) && accept.satisfied,",
           "        Standing::Checked(state) => {\n            (matches!(state, State::Satisfied) || (matches!(state, State::Stale) && accept.waived))\n                && accept.satisfied\n        }",
           ("Writfold.Core.Policy.met_spec", "Writfold.Core.Policy.met_default")),
    # policy: a pinned digest with nothing there now is moved, never same
    Mutant("pin-one-missing-same", "policy.rs",
           "            None => Pin::Moved,",
           "            None => Pin::Same,",
           ("Writfold.Core.Policy.pin_one_spec", "Writfold.Core.Policy.pin_one_same_iff")),
    # policy: an empty pin is not "same"
    Mutant("pin-all-empty-same", "policy.rs",
           "    if pins.is_empty() || any_unpinned(pins) {",
           "    if any_unpinned(pins) {",
           ("Writfold.Core.Policy.pin_all_spec",)),
    # policy: one moved pin moves the run
    Mutant("pin-all-misses-moved", "policy.rs",
           "        if is_moved(&pins[index]) {\n            return true;",
           "        if false {\n            return true;",
           ("Writfold.Core.Policy.any_moved_loop_spec",)),
    # policy: a waived gate is never read as passed
    Mutant("close-waived-passed", "policy.rs",
           "    if any_waived(met) {\n        return Close::Waived;",
           "    if any_waived(met) {\n        return Close::Passed;",
           ("Writfold.Core.Policy.close_spec",)),
    # policy: a moved policy is never read as complete
    Mutant("summary-skips-moved", "policy.rs",
           "    if is_moved(&facts.pin) {\n        return Summary::PolicyMoved;",
           "    if false {\n        return Summary::PolicyMoved;",
           ("Writfold.Core.Policy.summary_spec",)),
    # policy: a closed run with an open step is closed-incomplete
    Mutant("summary-ignores-closed", "policy.rs",
           "        if facts.run_closed {\n            return Summary::ClosedIncomplete;",
           "        if false {\n            return Summary::ClosedIncomplete;",
           ("Writfold.Core.Policy.summary_spec",)),
    # policy: a skipped, waived or attested step is never plain complete
    Mutant("summary-complete-with-skip", "policy.rs",
           "    if facts.repinned || !all_passed(closes) {",
           "    if facts.repinned {",
           ("Writfold.Core.Policy.summary_spec",)),
    # scope: an exclusion that matches keeps the path out
    Mutant("covers-ignores-exclusion", "scope.rs",
           "        if patterns[index].exclude && hit {\n            return false;",
           "        if false && hit {\n            return false;",
           ("Writfold.Core.Scope.covers_loop_spec",)),
    # scope: a scope with no pattern that includes covers nothing
    Mutant("covers-empty-includes", "scope.rs",
           "    let mut included = false;",
           "    let mut included = true;",
           ("Writfold.Core.Scope.covers_iff",)),
    # scope: an including pattern counts only when it matches
    Mutant("include-ignores-hit", "scope.rs",
           "    included || (!exclude && hit)",
           "    included || !exclude",
           ("Writfold.Core.Scope.include_spec",)),
    # scope: a `*` that led nowhere stretches by one more character
    Mutant("segment-no-backtrack", "scope.rs",
           "    if c.starred && c.at < pattern.len() && c.from < text.len() {",
           "    if false && c.at < pattern.len() && c.from < text.len() {",
           ("Writfold.Core.Scope.char_step_spec",)),
    # scope: `*` matches nothing too, at the end of a segment included
    Mutant("star-needs-a-char", "scope.rs",
           "        && *p == STAR\n",
           "        && *p == STAR\n        && c.j < text.len()\n",
           ("Writfold.Core.Scope.char_step_spec",)),
    # scope: `?` matches any one character
    Mutant("same-char-ignores-any", "scope.rs",
           "    pattern == ANY || pattern == text",
           "    (pattern == ANY && text == ANY) || pattern == text",
           ("Writfold.Core.Scope.same_char_spec",)),
    # scope: only `**` is a segment wildcard, not `*` followed by anything
    Mutant("globstar-one-star", "scope.rs",
           "    segment.len() == 2 && segment[0] == STAR && segment[1] == STAR",
           "    segment.len() == 2 && segment[0] == STAR",
           ("Writfold.Core.Scope.globstar_spec",)),
    # scope: `**` matches no segment too, at the end of a path included
    Mutant("globstar-needs-a-segment", "scope.rs",
           "        && globstar(w)\n",
           "        && globstar(w)\n        && c.j < parts.len()\n",
           ("Writfold.Core.Scope.path_step_spec",)),
    # scope: a path with segments left over after the pattern does not match
    Mutant("segments-accept-trailing", "scope.rs",
           "    let part = match parts.get(c.j) {",
           "    if let None = here {\n        return Next::Done(c.i == wanted.len());\n    }\n"
           "    let part = match parts.get(c.j) {",
           ("Writfold.Core.Scope.path_step_spec", "Writfold.Core.Scope.path_step_outside")),
    # plan writes: a step write stands only while the step is still current
    Mutant("recheck-current-ignored", "plan/recheck.rs",
           "            if is_current {\n                None",
           "            if true {\n                None",
           ("Writfold.Core.Recheck.still_stands_spec",)),
    # plan writes: a splice stands only while its ordinal is still the next one
    Mutant("recheck-ordinal-ignored", "plan/recheck.rs",
           "            if next != *ordinal {",
           "            if false {",
           ("Writfold.Core.Recheck.still_stands_spec",)),
    # plan writes: a root end template is not under a current step
    Mutant("recheck-root-needs-current", "plan/recheck.rs",
           "            if *parent_current && !is_current {",
           "            if !is_current {",
           ("Writfold.Core.Recheck.still_stands_spec",)),
    # plan writes: a write on an unplanned run stands only while no plan was set
    Mutant("recheck-ignores-plan", "plan/recheck.rs",
           "            if planned {\n                Some(Moved::Planned)",
           "            if false {\n                Some(Moved::Planned)",
           ("Writfold.Core.Recheck.still_stands_spec",)),
    # plan writes: the sidecar's state wins over the manifest's
    Mutant("writable-manifest-wins", "plan/recheck.rs",
           "    match sidecar_closed {",
           "    match manifest_closed {",
           ("Writfold.Core.Recheck.writable_spec", "Writfold.Core.Recheck.sidecar_wins",
            "Writfold.Core.Recheck.closed_refuses")),
    # decisions: accepting needs readiness
    Mutant("accepted-without-readiness", "decision.rs",
           "            State::Proposed => Some(needs(true, true, false, false, false)),",
           "            State::Proposed => Some(needs(false, true, false, false, false)),",
           ("Writfold.Core.Decision.step_spec",)),
    # decisions: verifying needs grounded evidence
    Mutant("verified-without-evidence", "decision.rs",
           "            State::Applied => Some(needs(false, false, false, true, false)),",
           "            State::Applied => Some(needs(false, false, false, false, false)),",
           ("Writfold.Core.Decision.step_spec",)),
    # decisions: a superseded decision is not superseded again
    Mutant("superseded-twice", "decision.rs",
           "            State::Superseded => None,",
           "            State::Superseded => Some(needs(false, false, false, false, true)),",
           ("Writfold.Core.Decision.step_spec",)),
    # decisions: landing is never written
    Mutant("landing-written", "decision.rs",
           "        State::Landing | State::Regressed | State::Other => None,",
           "        State::Landing => Some(needs(false, false, false, false, false)),\n"
           "        State::Regressed | State::Other => None,",
           ("Writfold.Core.Decision.step_spec",)),
    # law V (#275): where nothing is declared, a word is free
    Mutant("silence-closes", "vocab.rs",
           "        Fact::Unmet => Fit::Free,",
           "        Fact::Unmet => Fit::Misfit,",
           ("Writfold.Core.Vocab.placed_spec",)),
    # law V: a place that could not be read is never free
    Mutant("unread-frees", "vocab.rs",
           "        Fact::Unmet => Fit::Free,\n        Fact::Unknown => Fit::Untyped,",
           "        Fact::Unmet => Fit::Free,\n        Fact::Unknown => Fit::Free,",
           ("Writfold.Core.Vocab.placed_spec",)),
    # law V: a list that could not be read is never a misfit
    Mutant("untyped-is-misfit", "vocab.rs",
           "            Fact::Unknown => Fit::Untyped,",
           "            Fact::Unknown => Fit::Misfit,",
           ("Writfold.Core.Vocab.placed_spec",)),
    # law V: nor a fit
    Mutant("untyped-fits", "vocab.rs",
           "            Fact::Unknown => Fit::Untyped,",
           "            Fact::Unknown => Fit::Fits,",
           ("Writfold.Core.Vocab.placed_spec",)),
    # law V: a place is found by its fit, not missed
    Mutant("absent-inverted", "vocab.rs",
           "        if rank(&places[index]) == rank(wanted) {",
           "        if rank(&places[index]) != rank(wanted) {",
           ("Writfold.Core.Vocab.absent_loop_spec",)),
    # law V: a record's fit reads every place
    Mutant("all-first-wins", "vocab.rs",
           "pub fn all(places: &[Fit]) -> Fit {\n",
           "pub fn all(places: &[Fit]) -> Fit {\n    if !places.is_empty() {\n        return places[0];\n    }\n",
           ("Writfold.Core.Vocab.all_spec",)),
    # law V: one misfit decides, whatever is untyped
    Mutant("all-untyped-beats-misfit", "vocab.rs",
           "    if !absent(places, &Fit::Misfit) {\n        Fit::Misfit\n    } else if !absent(places, &Fit::Untyped) {\n        Fit::Untyped\n",
           "    if !absent(places, &Fit::Untyped) {\n        Fit::Untyped\n    } else if !absent(places, &Fit::Misfit) {\n        Fit::Misfit\n",
           ("Writfold.Core.Vocab.all_spec",)),
    # law V: an untyped record is never admitted
    Mutant("untyped-admits", "vocab.rs",
           "        Fit::Misfit | Fit::Untyped => false,",
           "        Fit::Misfit => false,\n        Fit::Untyped => true,",
           ("Writfold.Core.Vocab.admits_spec", "Writfold.Core.Vocab.untyped_never_admitted")),
    # law V: nothing judged never conforms
    Mutant("empty-conforms", "vocab.rs",
           "    } else if untyped > 0 || fits == 0 {",
           "    } else if untyped > 0 {",
           ("Writfold.Core.Vocab.conforms_spec", "Writfold.Core.Vocab.empty_never_conforms")),
    # law V: an untyped record keeps the KB from conforming
    Mutant("conforms-ignores-untyped", "vocab.rs",
           "    } else if untyped > 0 || fits == 0 {",
           "    } else if fits == 0 {",
           ("Writfold.Core.Vocab.conforms_spec",)),
    # law V over a count: two ends are told apart by their values, not their rows
    Mutant("count-rows", "vocab.rs",
           "    let seen = search(whole, differs(ends));",
           "    let seen = search(whole, ends.len() > 1);",
           ("Writfold.Core.Vocab.counted_spec",)),
    # law V over a count: a partial universe never says at most one
    Mutant("partial-is-one", "vocab.rs",
           "        Fact::Unknown => Fact::Unknown,\n    };\n    match ask {",
           "        Fact::Unknown => Fact::Met,\n    };\n    match ask {",
           ("Writfold.Core.Vocab.counted_spec",)),
    # law V over a count: an end not yet read is not a missing one
    Mutant("unread-is-zero", "vocab.rs",
           "    let some = search(whole, !ends.is_empty());",
           "    let some = search(true, !ends.is_empty());",
           ("Writfold.Core.Vocab.counted_spec",)),
    # law V over a count: an excess is a witness in any universe
    Mutant("unknown-hides-excess", "vocab.rs",
           "    let seen = search(whole, differ",
           "    let seen = search(whole, whole && differ",
           ("Writfold.Core.Vocab.counted_spec",)),
    # law V over a count: the pass finds the end that differs
    Mutant("differs-inverted", "vocab.rs",
           "        if first != here {",
           "        if first == here {",
           ("Writfold.Core.Vocab.differs_loop_spec",)),
    # citations of the vocabulary (#305): a vocabulary not read whole never says gone
    Mutant("partial-is-gone", "verdict.rs",
           "            if !whole {\n                Verdict::Unverifiable\n            } else if elsewhere {",
           "            if false {\n                Verdict::Unverifiable\n            } else if elsewhere {",
           ("Writfold.Core.Verdict.declared_spec",)),
    # citations of the vocabulary (#305): an ambiguous name is never settled by a choice
    Mutant("ambiguous-takes-first", "verdict.rs",
           "        Found::Ambiguous => Verdict::Unverifiable,",
           "        Found::Ambiguous => Verdict::Fresh,",
           ("Writfold.Core.Verdict.declared_spec",)),
    # citations of the vocabulary (#305): a pin that could not be taken is not a change
    Mutant("unread-is-changed", "verdict.rs",
           "            Pinned::Unread => Verdict::Unverifiable,",
           "            Pinned::Unread => Verdict::Changed,",
           ("Writfold.Core.Verdict.declared_spec",)),
    # citations of the vocabulary (#305): the same body under another name reads renamed
    Mutant("rename-ignored", "verdict.rs",
           "            } else if elsewhere {\n                Verdict::Renamed",
           "            } else if false {\n                Verdict::Renamed",
           ("Writfold.Core.Verdict.declared_spec",)),
    # a query in the vocabulary's words (#310): an unread value is never told
    Mutant("unknown-is-no", "query.rs",
           "        Seen::Unread => Fact::Unknown,",
           "        Seen::Unread => Fact::Unmet,",
           ("Writfold.Core.Query.holds_spec", "Writfold.Core.Query.holds_unread_unknown")),
    # a query (#310): nothing converts, a text is no integer
    Mutant("coerce-text", "query.rs",
           "            Lit::Int(_) => Fact::Unmet,\n        },\n        Seen::Bool",
           "            Lit::Int(_) => Fact::Met,\n        },\n        Seen::Bool",
           ("Writfold.Core.Query.holds_spec", "Writfold.Core.Query.holds_text_is_no_integer")),
    # a query (#310): a comparison is the one it names
    Mutant("le-is-lt", "query.rs",
           "        Op::Le => value <= bound,",
           "        Op::Le => value < bound,",
           ("Writfold.Core.Query.compare_spec",)),
    # a query (#310): a doubt stays a doubt under negation
    Mutant("negate-unknown-met", "query.rs",
           "        Fact::Unmet => Fact::Met,\n        Fact::Unknown => Fact::Unknown,",
           "        Fact::Unmet => Fact::Met,\n        Fact::Unknown => Fact::Met,",
           ("Writfold.Core.Query.negate_spec",)),
    # a query (#310): one unknown clause keeps a conjunction from matching
    Mutant("doubt-is-met", "query.rs",
           "            Fact::Unknown => doubt = true,",
           "            Fact::Unknown => {}",
           ("Writfold.Core.Query.matched_loop_spec",)),
    # a query (#310): one unmet clause decides a conjunction
    Mutant("miss-is-doubt", "query.rs",
           "            Fact::Unmet => return Fact::Unmet,",
           "            Fact::Unmet => doubt = true,",
           ("Writfold.Core.Query.matched_loop_spec",)),
    # a query (#310): "none" needs a whole scan
    Mutant("partial-is-none", "query.rs",
           "    search(whole && undecided == 0, rows != 0)",
           "    search(undecided == 0, rows != 0)",
           ("Writfold.Core.Query.any_spec",)),
    # a query (#310): "none" needs nothing undecided
    Mutant("undecided-is-none", "query.rs",
           "    search(whole && undecided == 0, rows != 0)",
           "    search(whole, rows != 0)",
           ("Writfold.Core.Query.any_spec",)),
    # an expectation (#316): "none" needs a whole scan
    Mutant("partial-holds", "query.rs",
           "        Expect::None => negate(found),",
           "        Expect::None => if rows == 0 { Fact::Met } else { Fact::Unmet },",
           ("Writfold.Core.Query.expect_spec",)),
    # an expectation (#316): a doubt never passes
    Mutant("unknown-is-zero", "query.rs",
           "        Expect::Some => found,",
           "        Expect::Some => if found == Fact::Unknown { Fact::Met } else { found },",
           ("Writfold.Core.Query.expect_spec",)),
    # lifecycle invariants (#297): a position out of range is never reached
    Mutant("at-one-past", "invariant.rs",
           "    if i < seen.len() { seen[i] } else { false }",
           "    if i <= seen.len() { seen[i] } else { false }",
           ("Writfold.Core.Invariant.at_spec",)),
    # lifecycle invariants (#297): a change leads to the state it ends at
    Mutant("entered-ignores-end", "invariant.rs",
           "        if b == t && at(seen, a) {",
           "        if at(seen, a) {",
           ("Writfold.Core.Invariant.entered_loop_spec", "Writfold.Core.Invariant.entered_spec",)),
    # lifecycle invariants (#297): a change counts from a state that was reached
    Mutant("entered-ignores-reached", "invariant.rs",
           "        if b == t && at(seen, a) {",
           "        if b == t {",
           ("Writfold.Core.Invariant.entered_loop_spec", "Writfold.Core.Invariant.entered_spec",)),
    # lifecycle invariants (#297): a round follows the changes
    Mutant("round-ignores-entry", "invariant.rs",
           "            entered(from, to, seen, t)\n        };",
           "            false\n        };",
           ("Writfold.Core.Invariant.entered_loop_spec", "Writfold.Core.Invariant.entered_spec", "Writfold.Core.Invariant.grow_loop_spec", "Writfold.Core.Invariant.grow_spec",)),
    # lifecycle invariants (#297): a round never reaches the blocked state
    Mutant("round-ignores-blocked", "invariant.rs",
           "        let now = if t == blocked {",
           "        let now = if false {",
           ("Writfold.Core.Invariant.grow_loop_spec", "Writfold.Core.Invariant.grow_spec",)),
    # lifecycle invariants (#297): the start is not the blocked state
    Mutant("seed-ignores-blocked", "invariant.rs",
           "        out.push(t == x && t != blocked);",
           "        out.push(t == x);",
           ("Writfold.Core.Invariant.seed_loop_spec", "Writfold.Core.Invariant.seed_spec",)),
    # lifecycle invariants (#297): as many rounds as there are states
    Mutant("reach-one-round-short", "invariant.rs",
           "    while round < n {\n        seen = grow",
           "    while round + 1 < n {\n        seen = grow",
           ("Writfold.Core.Invariant.reach_loop_total",)),
    # lifecycle invariants (#297): "never" holds when the end is not reached
    Mutant("no-path-unnegated", "invariant.rs",
           "    let seen = reach(from, to, n, a, n);\n    !at(&seen, b)",
           "    let seen = reach(from, to, n, a, n);\n    at(&seen, b)",
           ("Writfold.Core.Conform.no_path_implements",)),
    # lifecycle invariants (#297): "through z" searches with z left out
    Mutant("through-blocks-nothing", "invariant.rs",
           "    let seen = reach(from, to, n, a, z);",
           "    let seen = reach(from, to, n, a, n);",
           ("Writfold.Core.Conform.passes_via_implements",)),
    # lifecycle invariants (#297): a final state that is reached
    Mutant("can-finish-or", "invariant.rs",
           "        if at(&seen, t) && at(finals, t) {",
           "        if at(&seen, t) || at(finals, t) {",
           ("Writfold.Core.Invariant.can_finish_loop_spec",
            "Writfold.Core.Invariant.can_finish_loop_total")),
    # a path (#310): every hop is an edge
    Mutant("gap-in-chain", "walk.rs",
           "        if !has_edge(edges, at, next) {\n            return false;",
           "        if false {\n            return false;",
           ("Writfold.Core.Walk.chain_loop_spec",)),
    # a path (#310): the last node is the target
    Mutant("chain-ignores-end", "walk.rs",
           "    at == to\n}",
           "    true\n}",
           ("Writfold.Core.Walk.chain_loop_spec",)),
    # a path (#310): an edge is read from its tail to its head
    Mutant("edge-either-end", "walk.rs",
           "        if edge.0 == a && edge.1 == b {",
           "        if edge.0 == a || edge.1 == b {",
           ("Writfold.Core.Walk.has_edge_loop_spec",)),
    # the next steps (#310): nothing leaves a state by a change that is off the table
    Mutant("final-takes", "life.rs",
           "        Way::None => false,",
           "        Way::None => true,",
           ("Writfold.Core.Life.takes_spec", "Writfold.Core.Life.none_never_taken")),
    # the next steps (#310): an edge taken only by the way past is still written
    Mutant("past-not-listed", "life.rs",
           "        Way::Clean | Way::Past | Way::Either => true,",
           "        Way::Clean | Way::Either => true,\n        Way::Past => false,",
           ("Writfold.Core.Life.takes_spec",)),
    # law V over a chain (#292): the kind itself is a candidate, not only its parents
    # the words the readers share (#340): a closed word ends a link whatever its lifecycle says
    Mutant("live-ignores-status", "vocab.rs",
           "    if closed {\n        Fact::Unmet\n    } else if !told {",
           "    if false {\n        Fact::Unmet\n    } else if !told {",
           ("Writfold.Core.Vocab.live_spec", "Writfold.Core.Vocab.closed_never_live")),
    # an unread lifecycle does not make a link count
    Mutant("unread-lifecycle-counts", "vocab.rs",
           "    } else if !told {\n        Fact::Unknown",
           "    } else if !told {\n        Fact::Met",
           ("Writfold.Core.Vocab.live_spec",)),
    # a final state ends a link
    Mutant("final-counts", "vocab.rs",
           "    } else if last {\n        Fact::Unmet",
           "    } else if last {\n        Fact::Met",
           ("Writfold.Core.Vocab.live_spec",)),
    # an empty list is no value
    Mutant("empty-list-present", "vocab.rs",
           "        Held::List(text) => text,",
           "        Held::List(_) => true,",
           ("Writfold.Core.Vocab.present_spec",)),
    # a boolean is a value only for a key a field declares
    Mutant("bool-always-present", "vocab.rs",
           "        Held::Bool => typed,",
           "        Held::Bool => typed || true,",
           ("Writfold.Core.Vocab.present_spec",)),
    # a link's end (#343): an ID decides alone, whatever another name says
    Mutant("end-name-over-id", "vocab.rs",
           "    if id {\n        End::Id\n",
           "    if id && named == 0 {\n        End::Id\n",
           ("Writfold.Core.Vocab.link_end_spec", "Writfold.Core.Vocab.id_decides")),
    # a link's end: another name of two records is never a choice
    Mutant("end-ambiguous-chosen", "vocab.rs",
           "        End::Ambiguous\n    } else {\n        End::Missing",
           "        End::Name\n    } else {\n        End::Missing",
           ("Writfold.Core.Vocab.link_end_spec",)),
    # fit: an untyped record is refused no word
    Mutant("untyped-refused", "vocab.rs",
           "    } else if rank(&fit) == rank(&Fit::Untyped) {\n        Fact::Unknown",
           "    } else if rank(&fit) == rank(&Fit::Untyped) {\n        Fact::Unmet",
           ("Writfold.Core.Vocab.fit_is_spec",)),
    Mutant("parent-only", "vocab.rs",
           "        if at < listed.len() && listed[at] {",
           "        if at != kind && at < listed.len() && listed[at] {",
           ("Writfold.Core.Vocab.is_a_loop_spec",)),
    # law V: a declaration that could not be read is not a root
    Mutant("unread-is-root", "vocab.rs",
           "            Up::Unread => return search(false, found),",
           "            Up::Unread => return search(true, found),",
           ("Writfold.Core.Vocab.is_a_loop_spec",)),
    # law V: running out of fuel never says no
    Mutant("fuel-out-is-no", "vocab.rs",
           "        if fuel == 0 || at >= up.len() {\n            return search(false, found);",
           "        if fuel == 0 || at >= up.len() {\n            return search(true, found);",
           ("Writfold.Core.Vocab.is_a_loop_spec",)),
    # law V over a typed value: a text is no integer
    Mutant("string-is-int", "vocab.rs",
           "            Shape::Int(..) | Shape::Bool => Fact::Unmet,",
           "            Shape::Int(..) => Fact::Met,\n            Shape::Bool => Fact::Unmet,",
           ("Writfold.Core.Vocab.typed_spec",)),
    # law V: nor is a bool
    Mutant("bool-is-int", "vocab.rs",
           "            Shape::Text | Shape::Int(..) | Shape::OneOf => Fact::Unmet,",
           "            Shape::Int(..) => Fact::Met,\n            Shape::Text | Shape::OneOf => Fact::Unmet,",
           ("Writfold.Core.Vocab.typed_spec",)),
    # law V: a bound that is given holds
    Mutant("bound-open", "vocab.rs",
           "        Some(bound) => value <= bound,",
           "        Some(_) => true,",
           ("Writfold.Core.Vocab.within_spec",)),
    # law R over namespaces (#298): an ambiguity in the own namespace is never settled by the root
    Mutant("own-ambiguous-falls-through", "vocab.rs",
           "    } else if own > 1 {\n        Scope::Ambiguous",
           "    } else if own > 1 && root == 0 {\n        Scope::Ambiguous",
           ("Writfold.Core.Vocab.scoped_spec",)),
    # law T over data: nothing leaves a final state
    Mutant("final-leaves", "life.rs",
           "    if final_from || same {",
           "    if same {",
           ("Writfold.Core.Life.way_of_spec", "Writfold.Core.Life.final_never_leaves")),
    # law T over data: an unlisted edge is never written
    Mutant("unlisted-clean", "life.rs",
           "    } else if past {\n        Way::Past\n    } else {\n        Way::None",
           "    } else if past {\n        Way::Past\n    } else {\n        Way::Clean",
           ("Writfold.Core.Life.way_of_spec", "Writfold.Core.Life.unlisted_unwritten")),
    # law T over data: a change to the same state is not a change
    Mutant("same-written", "life.rs",
           "    if final_from || same {",
           "    if final_from {",
           ("Writfold.Core.Life.way_of_spec",)),
    # law T (#270): off the table, nothing is written, not even on the record
    Mutant("change-past-off-table", "life.rs",
           "        Way::None => Passage::Refused,",
           "        Way::None => answer,",
           ("Writfold.Core.Life.change_spec",)),
    # law T: a reopen is never clean
    Mutant("reopen-clean", "runs.rs",
           "            State::Closed | State::Other => Way::Past,",
           "            State::Closed | State::Other => Way::Either,",
           ("Writfold.Core.Runs.way_spec", "Writfold.Core.Runs.reopen_needs_reason")),
    # law T: a close of a closed run is never written
    Mutant("same-state-written", "runs.rs",
           "            State::Closed => Way::None,",
           "            State::Closed => Way::Either,",
           ("Writfold.Core.Runs.way_spec", "Writfold.Core.Runs.same_state_unwritten")),
    # law R: an unreadable sidecar never makes a run open
    Mutant("unreadable-reads-open", "runs.rs",
           "        Sidecar::Unreadable => State::Other,",
           "        Sidecar::Unreadable => State::Open,",
           ("Writfold.Core.Runs.state_spec", "Writfold.Core.Runs.unreadable_never_open")),
    # law T (#269): an edge off the decision table is never written
    Mutant("step-edge-any", "decision.rs",
           "            State::Proposed => Some(needs(true, true, false, false, false)),",
           "            State::Proposed | State::Draft => Some(needs(true, true, false, false, false)),",
           ("Writfold.Core.Decision.step_spec",)),
    # law T: nothing leaves superseded, the final state
    Mutant("step-final-leaves", "decision.rs",
           "            State::Proposed => Some(needs(false, false, false, false, false)),",
           "            State::Proposed | State::Superseded => Some(needs(false, false, false, false, false)),",
           ("Writfold.Core.Decision.step_spec",)),
    # investigations: a missing section stops the conclusion
    Mutant("conclude-ignores-section", "investigation.rs",
           "        checked_against: !checked_against,",
           "        checked_against: false,",
           ("Writfold.Core.Decision.conclude_spec",)),
    # investigations: every hypothesis is counted, the last included
    Mutant("conclude-skips-last", "investigation.rs",
           "    while index < hypotheses.len() {",
           "    while index + 1 < hypotheses.len() {",
           ("Writfold.Core.Decision.conclude_loop_spec",)),
    # investigations: an open hypothesis stops the conclusion
    Mutant("none-ignores-open", "investigation.rs",
           "        !self.checked_against && !self.scope_and_limits && self.open == 0",
           "        !self.checked_against && !self.scope_and_limits",
           ("Writfold.Core.Decision.none_spec",)),
    # verdict: a same blob is fresh (the table itself)
    Mutant("same-blob-changed", "verdict.rs",
           "        Observed::Code(Target::SameBlob) => Verdict::Fresh,",
           "        Observed::Code(Target::SameBlob) => Verdict::Changed,",
           ("Writfold.Core.Verdict.observed_spec",)),
    # verdict: a span found at other lines is moved, never fresh
    Mutant("moved-span-fresh", "verdict.rs",
           "        Some(Located::At(_, _)) => Verdict::Moved,\n        Some(Located::Absent) => Verdict::Changed,",
           "        Some(Located::At(_, _)) => Verdict::Fresh,\n        Some(Located::Absent) => Verdict::Changed,",
           ("Writfold.Core.Verdict.other_blob_spec",)),
    # verdict: a file too long to search is changed, never fresh
    Mutant("unsearched-fresh", "verdict.rs",
           "            if known {\n                Verdict::Changed",
           "            if known {\n                Verdict::Fresh",
           ("Writfold.Core.Verdict.other_blob_spec",)),
    # verdict (#90): with no cited blob known and no span, there is no evidence of a change
    Mutant("no-blob-no-span-changed", "verdict.rs",
           "            } else {\n                Verdict::Unverifiable\n",
           "            } else {\n                Verdict::Changed\n",
           ("Writfold.Core.Verdict.other_blob_spec",)),
    # verdict (#90): a cited commit absent from this clone is not a removal
    Mutant("rev-absent-gone", "verdict.rs",
           "        Absence::RevAbsent => Verdict::Unverifiable,",
           "        Absence::RevAbsent => Verdict::Gone,",
           ("Writfold.Core.Verdict.missing_spec",)),
    # verdict (#90): a work limit is never reported as a removal
    Mutant("capped-gone", "verdict.rs",
           "        Absence::Capped => Verdict::Unverifiable,",
           "        Absence::Capped => Verdict::Gone,",
           ("Writfold.Core.Verdict.missing_spec",)),
    # verdict (#90): a followed rename is never fresh
    Mutant("followed-span-fresh", "verdict.rs",
           "            Some(Located::Same) => Verdict::Moved,",
           "            Some(Located::Same) => Verdict::Fresh,",
           ("Writfold.Core.Verdict.missing_spec",)),
    # verdict: a mark never hides a change
    Mutant("mark-hides-change", "verdict.rs",
           "        Verdict::Changed | Verdict::Gone | Verdict::Expired => reached,\n        Verdict::Fresh\n",
           "        Verdict::Gone | Verdict::Expired => reached,\n        Verdict::Changed\n        | Verdict::Fresh\n",
           ("Writfold.Core.Verdict.with_mark_spec",)),
    # verdict: decide applies the authored mark (#212)
    Mutant("decide-drops-mark", "verdict.rs",
           "    with_mark(observed(fact), marked)",
           "    with_mark(observed(fact), false)",
           ("Writfold.Core.Verdict.decide_spec",)),
    # verdict: the protocol first, then the kind, then the operation
    Mutant("handshake-kind-as-op", "verdict.rs",
           "            } else if !d.lists_kind {\n                Handshake::Kind",
           "            } else if !d.lists_kind {\n                Handshake::Op",
           ("Writfold.Core.Verdict.handshake_spec",)),
    # verdict: a reply counts only after an agreed handshake
    Mutant("exchange-ignores-handshake", "verdict.rs",
           "    if !matches!(handshake, Handshake::Agreed) || !clean_exit {",
           "    if !clean_exit {",
           ("Writfold.Core.Verdict.exchange_said_iff", "Writfold.Core.Verdict.exchange_spec",)),
    # verdict: exactly one reply counts, not the first of two
    Mutant("exchange-first-of-two", "verdict.rs",
           "    if replies.len() != 1 {",
           "    if replies.is_empty() {",
           ("Writfold.Core.Verdict.exchange_said_iff", "Writfold.Core.Verdict.exchange_spec")),
    # verdict: a reply whose age cannot be read is expired
    Mutant("aged-keeps-unreadable", "verdict.rs",
           "            None => Checker::Expired,\n        },",
           "            None => cached,\n        },",
           ("Writfold.Core.Verdict.aged_spec",)),
    # verdict: the token's own ttl comes before the kind's default
    Mutant("lifetime-token-as-default", "verdict.rs",
           "        Some(ttl) => Lifetime::Token(ttl),",
           "        Some(ttl) => Lifetime::Default(ttl),",
           ("Writfold.Core.Verdict.lifetime_spec",)),
    Mutant("expired-at-equality", "verdict.rs",
           "    now - seen > ttl\n", "    now - seen >= ttl\n",
           ("Writfold.Core.Verdict.expired_spec",)),
    # verdict: far past the end of i64, the sign alone decides expiry
    Mutant("expired-overflow-kept", "verdict.rs",
           "    if seen < 0 && now > i64::MAX + seen {\n        return true;",
           "    if seen < 0 && now > i64::MAX + seen {\n        return false;",
           ("Writfold.Core.Verdict.expired_spec",)),
    # verdict: the cited lines must lie inside the file
    Mutant("window-cited-off-by-one", "verdict/locate.rs",
           "    if last <= lines {",
           "    if last < lines {",
           ("Writfold.Core.Verdict.window_spec",)),
    # verdict: the cited window comes before any other
    Mutant("place-ignores-cited", "verdict/locate.rs",
           "    if cited {\n        return Place::Same;",
           "    if false {\n        return Place::Same;",
           ("Writfold.Core.Verdict.place_same_iff", "Writfold.Core.Verdict.place_at_iff", "Writfold.Core.Verdict.place_absent_iff",)),
    # check receipts: an unverifiable answer is never shared
    Mutant("recordable-unverifiable", "verdict/recorded.rs",
           "        Checker::Said(said) => !matches!(said, Said::Unverifiable),",
           "        Checker::Said(_) => true,",
           ("Writfold.Core.Recorded.recordable_iff",)),
    # check receipts: only a told statement may decide (#212)
    Mutant("usable-unverifiable", "verdict/recorded.rs",
           "    !matches!(s.said, Said::Unverifiable)",
           "    !matches!(s.said, Said::Gone)",
           ("Writfold.Core.Recorded.usable_spec",)),
    # check receipts: a date more than an hour ahead is unusable
    Mutant("recorded-age-no-skew", "verdict/recorded.rs",
           "    if now <= i64::MAX - CLOCK_SKEW && checked_at > now + CLOCK_SKEW {",
           "    if now <= i64::MAX - CLOCK_SKEW && checked_at > now {",
           ("Writfold.Core.Recorded.recorded_age_spec",)),
    # check receipts: the newer statement comes first
    Mutant("before-prefers-older", "verdict/recorded.rs",
           "        return a.age < b.age;",
           "        return a.age > b.age;",
           ("Writfold.Core.Recorded.before_spec",)),
    # check receipts: on a tie the first receipt is kept
    Mutant("better-tie-takes-later", "verdict/recorded.rs",
           "                if before(candidate, kept) {",
           "                if !before(kept, candidate) {",
           ("Writfold.Core.Recorded.better_spec",)),
    # check receipts: on a full tie a receipt wins over the local statement
    Mutant("newest-local-on-tie", "verdict/recorded.rs",
           "                if before(&s, &recorded[i]) {",
           "                if !before(&recorded[i], &s) {",
           ("Writfold.Core.Recorded.newest_spec",)),
    # walk: a skipped edge keeps coverage partial
    Mutant("complete-ignores-skipped", "walk.rs",
           "    frontier == 0 && skipped == 0",
           "    frontier == 0",
           ("Writfold.Core.Walk.complete_iff",)),
    # lint: a warning blocks only under --deny-warnings
    Mutant("blocks-any-warning", "diag/mod.rs",
           "    errors > 0 || (deny && warnings > 0)",
           "    errors > 0 || warnings > 0",
           ("Writfold.Core.Walk.blocks_iff",)),
    # find: a record is shown once, under the first tier that found it
    Mutant("admit-shows-twice", "find.rs",
           "    shown < limit && !seen && passes",
           "    shown < limit && passes",
           ("Writfold.Core.Walk.admit_iff",)),
    # command: --help is exactly those bytes
    Mutant("is-help-wrong-byte", "command/mod.rs",
           "        && word[1] == b'-'",
           "        && word[1] == b'h'",
           ("Writfold.Core.Command.is_help_spec",)),
    # command: every word of a rule's prefix is compared, the last included
    Mutant("named-skips-last", "command/mod.rs",
           "    while i < prefix.len() {\n        if !crate::bytes::same(&prefix[i], &words[i]) {",
           "    while i + 1 < prefix.len() {\n        if !crate::bytes::same(&prefix[i], &words[i]) {",
           ("Writfold.Core.Command.named_loop_spec",)),
    # command: --help stops a match only when it is the one word after the prefix
    Mutant("named-help-not-alone", "command/mod.rs",
           "    !(words.len() - prefix.len() == 1 && is_help(&words[prefix.len()]))",
           "    !(words.len() - prefix.len() >= 1 && is_help(&words[prefix.len()]))",
           ("Writfold.Core.Command.named_loop_spec",)),
    # command (#228): every element of a gate argv is checked for && and ||
    Mutant("operator-first-only", "command/direct.rs",
           "        if operator(&argv[i]) {",
           "        if i == 0 && operator(&argv[i]) {",
           ("Writfold.Core.Direct.direct_loop_spec",)),
    Mutant("shell-word-ignored", "command/direct.rs",
           "    if first_reserved {",
           "    if !first_reserved {",
           ("Writfold.Core.Direct.direct_spec",)),
    Mutant("operator-accepts-one-byte", "command/direct.rs",
           "    word.len() == 2\n",
           "    word.len() >= 1\n",
           ("Writfold.Core.Direct.operator_spec",)),
    # find: a one-token query needs four characters
    Mutant("query-ok-three-chars", "find.rs",
           "    query.len() >= 2 || (query.len() == 1 && query[0].len() >= 4)",
           "    query.len() >= 2 || (query.len() == 1 && query[0].len() >= 3)",
           ("Writfold.Core.Find.query_ok_spec",)),
    # find: every character of a prefix is compared, the last included
    Mutant("starts-skips-last", "find.rs",
           "    while i < start.len() {",
           "    while i + 1 < start.len() {",
           ("Writfold.Core.Find.starts_loop_spec",)),
    # find: the query token begins the name token, not the other way round
    Mutant("next-from-reversed", "find.rs",
           "        if starts(&name[j], q) {",
           "        if starts(q, &name[j]) {",
           ("Writfold.Core.Find.next_from_loop_spec",)),
    # find: each query token takes its own name token
    Mutant("prefixed-reuses-token", "find.rs",
           "            Some(j) => at = j + 1,",
           "            Some(j) => at = j,",
           ("Writfold.Core.Find.prefixed_loop_spec",)),
    # idle: the first of equal newest stamps is named
    Mutant("newest-last-of-equal", "idle.rs",
           "            Some((_, at)) => *stamp > at,",
           "            Some((_, at)) => *stamp >= at,",
           ("Writfold.Core.Idle.newer_spec",)),
    # idle: the age is compared over the integers, not after holding it in i64
    Mutant("idle-saturated-compare", "idle.rs",
           "            if crate::verdict::expired(now, last, age) {",
           "            if since(now, last) > age {",
           ("Writfold.Core.Idle.idle_spec",)),
    # idle: past the end of i64 the seconds shown are its end
    Mutant("since-off-by-one", "idle.rs",
           "    if last < 0 && now > i64::MAX + last {\n        return i64::MAX;",
           "    if last < 0 && now > i64::MAX + last {\n        return i64::MAX - 1;",
           ("Writfold.Core.Idle.since_spec",)),
    # order: at the first differing byte, the smaller sorts first
    Mutant("less-larger-byte", "order.rs",
           "            return a[i] < b[i];",
           "            return a[i] > b[i];",
           ("Writfold.Core.Order.less_loop_spec",)),
    # order: a name never sorts before itself
    Mutant("less-equal-names", "order.rs",
           "    a.len() < b.len()\n}",
           "    a.len() <= b.len()\n}",
           ("Writfold.Core.Order.less_loop_spec",)),
    # order: the lower seq is judged first
    Mutant("precedes-higher-seq", "order.rs",
           "        return seq_a < seq_b;",
           "        return seq_a > seq_b;",
           ("Writfold.Core.Order.precedes_spec",)),
    # store: a receipt stands in only under the pin (#4)
    Mutant("recorded-any-basis", "store.rs",
           "        Basis::Pin => declared_max_age && within_age,\n        Basis::Head => false,",
           "        Basis::Pin => declared_max_age && within_age,\n        Basis::Head => declared_max_age && within_age,",
           ("Writfold.Core.Store.code_recorded_iff", "Writfold.Core.Store.code_head_never_recorded")),
    # store: a receipt stands in only while within recorded_max_age (#4)
    Mutant("recorded-ignores-age", "store.rs",
           "        Basis::Pin => declared_max_age && within_age,",
           "        Basis::Pin => declared_max_age,",
           ("Writfold.Core.Store.code_recorded_iff",)),
    # store: a verdict this machine reached beats any receipt (#4)
    Mutant("receipt-beats-local", "store.rs",
           "        | Verdict::Due => false,",
           "        | Verdict::Due => recorded,",
           ("Writfold.Core.Store.code_local_wins", "Writfold.Core.Store.use_recorded_iff")),
    # store: an unverifiable pinned verdict is never recorded (#4)
    Mutant("pin-records-unverifiable", "store.rs",
           "    !matches!(judged, Verdict::Unverifiable)",
           "    true",
           ("Writfold.Core.Store.code_recorded_unverifiable_never",)),
    # order: the statement that stands is the newest, not the oldest (#15)
    Mutant("newest-keeps-oldest", "order.rs",
           "                Some(b) => precedes(items[b].seq, &items[b].name, items[i].seq, &items[i].name),",
           "                Some(b) => precedes(items[i].seq, &items[i].name, items[b].seq, &items[b].name),",
           ("Writfold.Core.Order.newest_loop_spec",)),
    # order: only a statement that stands can be the newest (#15)
    Mutant("newest-ignores-stands", "order.rs",
           "        if items[i].stands {",
           "        if true {",
           ("Writfold.Core.Order.newest_loop_spec",)),
    # subject: another checkout of the KB's repository is never judged
    Mutant("pick-recorded-checkout", "subject.rs",
           "    if recorded && !recorded_is_kb {",
           "    if recorded {",
           ("Writfold.Core.Subject.pick_spec",
            "Writfold.Core.Subject.recorded_never_kb_checkout")),
    # subject: the enclosing repository wins only when it is not the KB's
    Mutant("pick-here-even-kb", "subject.rs",
           "    if here && !here_is_kb {",
           "    if here {",
           ("Writfold.Core.Subject.pick_spec",
            "Writfold.Core.Subject.unchanged_unless_checkout")),
    # subject: a recorded checkout outside any repository is the KB's own
    Mutant("pick-checkout-nothing", "subject.rs",
           "    if recorded {\n        return Pick::Kb;",
           "    if recorded {\n        return Pick::Nothing;",
           ("Writfold.Core.Subject.pick_spec",
            "Writfold.Core.Subject.some_subject")),
    # miss (#22): only the first five rows count as found; a kernel that
    # looks at the first row alone offers a target found at rank five
    Mutant("miss-first-row-only", "miss.rs",
           "pub const FIRST: usize = 5;\n",
           "pub const FIRST: usize = 1;\n",
           ("Writfold.Core.Miss.proposal_only_after_miss",
            "Writfold.Core.Miss.offer_iff")),
    # miss (#22): membership counts the first row too; a loop that starts
    # at the second row misses a target found at rank one
    Mutant("miss-found-skips-first", "miss.rs",
           "    let mut i = 0;\n    while i < hits.len() && i < FIRST {\n",
           "    let mut i = 1;\n    while i < hits.len() && i < FIRST {\n",
           ("Writfold.Core.Miss.found_spec",)),
    # miss (#22): a phrase that names one record already is never offered
    Mutant("miss-one-exact-offered", "miss.rs",
           "    if exact > 0 {\n        Offer::Named\n",
           "    if exact > 1 {\n        Offer::Named\n",
           ("Writfold.Core.Miss.no_proposal_when_phrase_names_another",
            "Writfold.Core.Miss.offer_iff")),
    # miss (#22): nor one that is ambiguous among several
    Mutant("miss-ambiguous-offered", "miss.rs",
           "    if exact > 0 {\n        Offer::Named\n",
           "    if exact == 1 {\n        Offer::Named\n",
           ("Writfold.Core.Miss.no_proposal_when_phrase_names_another",
            "Writfold.Core.Miss.offer_iff")),
    # miss (#22): a target that cannot carry aliases is not offered
    Mutant("miss-unsupported-offered", "miss.rs",
           "    } else if !eligible {\n        Offer::Ineligible\n",
           "    } else if !eligible {\n        Offer::Offer\n",
           ("Writfold.Core.Miss.offer_iff",)),
    # miss (#22): a qualifying miss is offered
    Mutant("miss-always-refuses", "miss.rs",
           "    } else {\n        Offer::Offer\n    }\n",
           "    } else {\n        Offer::Ineligible\n    }\n",
           ("Writfold.Core.Miss.offer_iff",)),
    # miss (#22): accepting writes only on the target's bytes as proposed
    Mutant("alias-pin-ignored", "miss.rs",
           "            if eligible_now && pin_matches {\n",
           "            if eligible_now {\n",
           ("Writfold.Core.Miss.apply_iff",)),
    # miss (#22): accepting rechecks the miss against the current KB
    Mutant("alias-recheck-ignored", "miss.rs",
           "            if eligible_now && pin_matches {\n",
           "            if pin_matches {\n",
           ("Writfold.Core.Miss.apply_iff",)),
    # miss (#22): a phrase another record owns is refused, never a retry
    Mutant("alias-collision-retried", "miss.rs",
           "        Owner::Other => Accept::Refuse,\n",
           "        Owner::Other => Accept::AlreadyApplied,\n",
           ("Writfold.Core.Miss.retry_iff",)),
    # brief (#339): never more open runs listed than the limit
    Mutant("brief-listed-past-limit", "brief.rs",
           "    if open <= limit { open } else { limit }\n",
           "    if open <= limit { open } else { open }\n",
           ("Writfold.Core.Brief.listed_spec",)),
    # brief (#339): every open run not listed is counted
    Mutant("brief-left-uncounted", "brief.rs",
           "    open - listed(open, limit)\n",
           "    open - open\n",
           ("Writfold.Core.Brief.left_spec",)),
    # home (#328): two asset projects are ambiguous, never the KB
    Mutant("home-ambiguous-falls-to-kb", "home.rs",
           "    if assets > 1 {\n",
           "    if assets > 1 && !inside {\n",
           ("Writfold.Core.Home.home_spec",)),
    # home (#328): the KB is home only for a working directory inside it
    Mutant("home-kb-anywhere", "home.rs",
           "    if inside {\n",
           "    if inside || true {\n",
           ("Writfold.Core.Home.home_spec",)),
    # home (#328): a project directory decides alone
    Mutant("home-directory-ignored", "home.rs",
           "    if directory {\n",
           "    if directory && assets == 0 {\n",
           ("Writfold.Core.Home.home_spec", "Writfold.Core.Home.directory_wins")),
    # gate lines: a gate is skipped only when every step naming it was
    Mutant("skipped-any-step", "policy/lines.rs",
           "        if !is_skipped(&owners[index]) {",
           "        if false {",
           ("Writfold.Core.Policy.all_skipped_loop_spec",
            "Writfold.Core.Policy.all_skipped_spec")),
    # gate lines: a gate no step names is not skipped
    Mutant("skipped-unnamed", "policy/lines.rs",
           "    if owners.is_empty() {\n        return false;",
           "    if owners.is_empty() {\n        return true;",
           ("Writfold.Core.Policy.all_skipped_spec",)),
    # gate lines: a gate not skipped is owed until met
    Mutant("owed-ignores-skip", "policy/lines.rs",
           "        if !listed[index].skipped && !listed[index].met {",
           "        if !listed[index].met {",
           ("Writfold.Core.Policy.owed_met_loop_spec",)),
    # gate lines: a stale plan does not close
    Mutant("closes-stale", "policy/lines.rs",
           "    matches!(summary, Summary::Complete) || matches!(summary, Summary::CompleteWithExceptions)",
           "    matches!(summary, Summary::Complete)\n        || matches!(summary, Summary::CompleteWithExceptions)\n        || matches!(summary, Summary::CompleteStale)",
           ("Writfold.Core.Policy.closes_spec",)),
    # gate lines: an invalid receipt or definition keeps the lines unclean
    Mutant("clean-ignores-invalid", "policy/lines.rs",
           "    closes(summary) && owed_met(listed) && valid",
           "    closes(summary) && owed_met(listed)",
           ("Writfold.Core.Policy.lines_clean_iff",)),
    # find: the later tiers stop only when no hit could be shown
    Mutant("full-late", "find.rs",
           "    shown >= limit",
           "    shown > limit",
           ("Writfold.Core.Walk.full_spec", "Writfold.Core.Walk.not_full_admits")),
    # find: the rows walk every tier's hits once, in order (show, 20 November 2026)
    Mutant("show-ignores-seen", "find.rs",
           "        if admit(shown.len(), limit, among(&records, hit.record), hit.passes) {",
           "        if admit(shown.len(), limit, false, hit.passes) {",
           ("Writfold.Core.Show.show_loop_spec",)),
    Mutant("show-records-wrong", "find.rs",
           "            records.push(hit.record);",
           "            records.push(0);",
           ("Writfold.Core.Show.show_loop_spec",)),
    Mutant("among-skips-last", "find.rs",
           "    while i < records.len() {",
           "    while i + 1 < records.len() {",
           ("Writfold.Core.Show.among_loop_spec",)),
    # find: stop after the exact tier only on exactly one record
    Mutant("exact-stops-on-many", "find.rs",
           "    id_shaped && exact_hits == 1",
           "    id_shaped && exact_hits >= 1",
           ("Writfold.Core.Show.exact_stops_spec",)),
    # find --context (#25): a stable partition in the name tiers, nothing moved elsewhere
    Mutant("context-order-first-skips-last", "find.rs",
           "    while i < in_context.len() {",
           "    while i + 1 < in_context.len() {",
           ("Writfold.Core.Context.loop0_spec",)),
    Mutant("context-order-rest-inverted", "find.rs",
           "            if all || in_context[j] == rest {",
           "            if all || in_context[j] != rest {",
           ("Writfold.Core.Context.loop1_spec",)),
    Mutant("context-order-text-reordered", "find.rs",
           "    let all = !name_tier;",
           "    let all = name_tier;",
           ("Writfold.Core.Context.context_order_spec",)),
    # find: neighbour lines only on a strong hit, at most k of them
    Mutant("strong-many-normalized", "find.rs",
           "    exact || (normalized && normalized_hits == 1)",
           "    exact || (normalized && normalized_hits >= 1)",
           ("Writfold.Core.Context.strong_spec",)),
    Mutant("neighbours-unbounded", "find.rs",
           "            shown: k,",
           "            shown: edges,",
           ("Writfold.Core.Context.neighbours_spec",)),
    Mutant("neighbours-weak-lines", "find.rs",
           "        Lines { shown: 0, more: 0 }",
           "        Lines { shown: edges, more: 0 }",
           ("Writfold.Core.Context.neighbours_spec",)),
    # decision status --set: the flags fit the change (20 November 2026)
    Mutant("flags-actor-inverted", "decision.rs",
           "    if needs.actor && !got.actor {",
           "    if needs.actor && got.actor {",
           ("Writfold.Core.Decision.flags_none_iff", "Writfold.Core.Decision.flags_actor_first")),
    Mutant("flags-commit-not-refused", "decision.rs",
           "    if !needs.commit && got.commit {",
           "    if needs.commit && got.commit {",
           ("Writfold.Core.Decision.flags_none_iff",)),
    Mutant("flags-run-or-repo-ignored", "decision.rs",
           "    if !needs.evidence && got.run_or_repo {",
           "    if needs.evidence && got.run_or_repo {",
           ("Writfold.Core.Decision.flags_none_iff",)),
    # decision status --set: written only when every needed fact holds
    Mutant("writes-ignores-grounded", "decision.rs",
           "        && (!needs.evidence || facts.grounded)",
           "        && (!needs.evidence || facts.on_ref)",
           ("Writfold.Core.Decision.writes_spec",)),
    Mutant("writes-ignores-successor", "decision.rs",
           "        && (!needs.successor || facts.successor)",
           "        && (needs.successor || facts.successor)",
           ("Writfold.Core.Decision.writes_spec",)),
    # checklist: an item the `snapshot` list names needs a look that kept one
    Mutant("covered-ignores-snapshot", "checklist.rs",
           "        Item::Supported => !unsnapped,",
           "        Item::Supported => true,",
           ("Writfold.Core.Checklist.covered_under_spec",)),
    # ---- delivery modes, second round (17 November 2026) ----
    # delivery: an obligation is met under its own policy, not by any met word
    Mutant("delivery-accept-ignored", "delivery.rs",
           "    !crate::policy::met(owed.standing, &owed.accept)",
           "    !owed.standing.met()",
           ("Writfold.Core.Delivery.unmet_spec",)),
    # delivery: ready is every obligation met under its policy, not a met standing
    Mutant("ready-from-standing", "delivery.rs",
           "    if owed.is_empty() {\n        return false;\n    }\n    match first_unmet(owed) {\n        None => true,\n        Some(_) => false,\n    }",
           "    standing(owed).met()",
           ("Writfold.Core.Delivery.ready_iff",)),
    # delivery: refused only when the first unmet obligation stands on a met word
    Mutant("refused-any-unmet", "delivery.rs",
           "        Some(index) => owed[index].standing.met(),",
           "        Some(_) => true,",
           ("Writfold.Core.Delivery.refused_iff",)),
    # delivery: a step's deliver gate is met exactly when the candidate is ready
    Mutant("fact-accepts-when-unready", "delivery.rs",
           "    let taken = ready(owed);",
           "    let taken = true;",
           ("Writfold.Core.Delivery.fact_met_iff_ready",)),
    # delivery: the last obligation counts too
    Mutant("first-unmet-skips-last", "delivery.rs",
           "    while index < owed.len() {\n        if unmet(&owed[index]) {\n            return Some(index);",
           "    while index + 1 < owed.len() {\n        if unmet(&owed[index]) {\n            return Some(index);",
           ("Writfold.Core.Delivery.first_unmet_loop_spec",)),
    # delivery: a withdrawn candidate never decides
    Mutant("deciding-counts-withdrawn", "delivery.rs",
           "        if is_open(&places[index]) {",
           "        if !is_bound(&places[index]) {",
           ("Writfold.Core.Delivery.deciding_loop_spec",)),
    # delivery: a withdrawn candidate is passed over, not the end of the scan
    Mutant("deciding-stops-at-withdrawn", "delivery.rs",
           "        if is_bound(&places[index]) {\n            return None;",
           "        if !is_open(&places[index]) {\n            return None;",
           ("Writfold.Core.Delivery.deciding_loop_spec",)),
    # delivery: posted:<mode> is open until a post record exists
    Mutant("posted-always", "delivery.rs",
           "    if recorded {\n        Standing::Attested",
           "    if true {\n        Standing::Attested",
           ("Writfold.Core.Delivery.posted_spec",)),
    # delivery: a post record is a statement, never a passing check
    Mutant("posted-satisfied", "delivery.rs",
           "        Standing::Attested\n    } else {\n        Standing::Checked(State::Open)",
           "        Standing::Checked(State::Satisfied)\n    } else {\n        Standing::Checked(State::Open)",
           ("Writfold.Core.Delivery.posted_spec", "Writfold.Core.Delivery.posted_never_satisfied")),
    # delivery guard: a postable candidate is same
    Mutant("postable-drops-same", "delivery.rs",
           "    seen.same && seen.ready && seen.live && seen.routed && !seen.spent",
           "    seen.ready && seen.live && seen.routed && !seen.spent",
           ("Writfold.Core.Delivery.postable_spec",)),
    # delivery guard: a postable candidate is ready
    Mutant("postable-drops-ready", "delivery.rs",
           "    seen.same && seen.ready && seen.live && seen.routed && !seen.spent",
           "    seen.same && seen.live && seen.routed && !seen.spent",
           ("Writfold.Core.Delivery.postable_spec",)),
    # delivery guard: a postable candidate is live
    Mutant("postable-drops-live", "delivery.rs",
           "    seen.same && seen.ready && seen.live && seen.routed && !seen.spent",
           "    seen.same && seen.ready && seen.routed && !seen.spent",
           ("Writfold.Core.Delivery.postable_spec",)),
    # delivery guard: a postable candidate is routed
    Mutant("postable-drops-routed", "delivery.rs",
           "    seen.same && seen.ready && seen.live && seen.routed && !seen.spent",
           "    seen.same && seen.ready && seen.live && !seen.spent",
           ("Writfold.Core.Delivery.postable_spec",)),
    # delivery guard: a posted candidate is spent
    Mutant("postable-drops-spent", "delivery.rs",
           "    seen.same && seen.ready && seen.live && seen.routed && !seen.spent",
           "    seen.same && seen.ready && seen.live && seen.routed",
           ("Writfold.Core.Delivery.postable_spec",)),
    # delivery guard: known bytes need one postable candidate, not every candidate ready
    Mutant("guard-known-all", "delivery.rs",
           "        Body::Known => guard_any(seen),",
           "        Body::Known => guard_any(seen) && guard_all(seen),",
           ("Writfold.Core.Delivery.guard_allow_iff",)),
    # delivery guard: unread bytes under a route never pass
    Mutant("guard-unread-deny-allows", "delivery.rs",
           "            Unread::Deny => false,",
           "            Unread::Deny => guard_all(seen),",
           ("Writfold.Core.Delivery.guard_allow_iff", "Writfold.Core.Delivery.guard_deny_unread")),
    # delivery guard: a withdrawn candidate need not be ready
    Mutant("guard-all-counts-withdrawn", "delivery.rs",
           "        if seen[index].live && !seen[index].ready {",
           "        if !seen[index].ready {",
           ("Writfold.Core.Delivery.guard_all_loop_spec",)),
    # delivery guard: the last candidate counts for the all-ready rule
    Mutant("guard-all-skips-last", "delivery.rs",
           "    while index < seen.len() {\n        if seen[index].live && !seen[index].ready {",
           "    while index + 1 < seen.len() {\n        if seen[index].live && !seen[index].ready {",
           ("Writfold.Core.Delivery.guard_all_loop_spec",)),
    # delivery guard: the last candidate may hold the bytes
    Mutant("guard-any-skips-last", "delivery.rs",
           "    while index < seen.len() {\n        if postable(&seen[index]) {",
           "    while index + 1 < seen.len() {\n        if postable(&seen[index]) {",
           ("Writfold.Core.Delivery.guard_any_loop_spec",)),
    # ---- end delivery modes, second round ----
    # ---- the current run of a seat (17 November 2026) ----
    # pointer: a session pointer decides before the work tree's
    Mutant("level-tree-before-session", "pointer.rs",
           "    if is_set(session) {\n        return Some(Level::Session);\n    }\n    if is_set(tree) {\n        return Some(Level::Tree);\n    }",
           "    if is_set(tree) {\n        return Some(Level::Tree);\n    }\n    if is_set(session) {\n        return Some(Level::Session);\n    }",
           ("Writfold.Core.Pointer.level_spec",
            "Writfold.Core.Pointer.open_spec",
            "Writfold.Core.Pointer.session_decides",
            "Writfold.Core.Pointer.ended_not_skipped")),
    # pointer: a pointer to a run the KB lacks is set, and so not skipped
    Mutant("is-set-skips-gone", "pointer.rs",
           "    !matches!(one, Pointer::Unset)",
           "    !matches!(one, Pointer::Unset | Pointer::Gone)",
           ("Writfold.Core.Pointer.is_set_spec",
            "Writfold.Core.Pointer.level_spec",
            "Writfold.Core.Pointer.open_spec",
            "Writfold.Core.Pointer.session_decides",
            "Writfold.Core.Pointer.tree_decides",
            "Writfold.Core.Pointer.ended_not_skipped")),
    # pointer: a closed run at the deciding level is not skipped for an open one below
    Mutant("open-skips-closed-session", "pointer.rs",
           "        Some(Level::Session) => matches!(session, Pointer::Open),",
           "        Some(Level::Session) => matches!(session, Pointer::Open) || matches!(tree, Pointer::Open),",
           ("Writfold.Core.Pointer.open_spec",
            "Writfold.Core.Pointer.session_decides",
            "Writfold.Core.Pointer.ended_not_skipped")),
    # pointer: only an open run is an open current run
    Mutant("open-shared-any-run", "pointer.rs",
           "        Some(Level::Shared) => matches!(shared, Pointer::Open),",
           "        Some(Level::Shared) => true,",
           ("Writfold.Core.Pointer.open_spec",
            "Writfold.Core.Pointer.shared_alone",
            "Writfold.Core.Pointer.ended_not_skipped")),
    # pointer: the shared pointer is always written
    Mutant("writes-shared-only-without-session", "pointer.rs",
           "        shared: true,",
           "        shared: !has_session,",
           ("Writfold.Core.Pointer.writes_spec",)),
    # pointer: a seat with a session writes its session pointer
    Mutant("writes-no-session", "pointer.rs",
           "        session: has_session,",
           "        session: false,",
           ("Writfold.Core.Pointer.writes_spec",
            "Writfold.Core.Pointer.writer_reads_its_run")),
    # ---- plan repin (17 November 2026) ----
    # repin: the entry in force is one that applies
    Mutant("in-force-inverted", "policy/repin.rs",
           "        if applies[index] {",
           "        if !applies[index] {",
           ("Writfold.Core.Policy.in_force_loop_spec",)),
    # repin: the oldest entry counts when no newer one applies
    Mutant("in-force-skips-oldest", "policy/repin.rs",
           "    while index > 0 {",
           "    while index > 1 {",
           ("Writfold.Core.Policy.in_force_loop_spec",)),
    # repin: a closed run takes no repin
    Mutant("repin-closed-run", "policy/repin.rs",
           "    if !writable {",
           "    if false {",
           ("Writfold.Core.Policy.repin_check_spec", "Writfold.Core.Policy.repin_ok_iff",
            "Writfold.Core.Policy.repin_closed_refused")),
    # repin: a pin file that does not read is not adopted
    Mutant("repin-ignores-invalid", "policy/repin.rs",
           "    if !valid {",
           "    if false {",
           ("Writfold.Core.Policy.repin_check_spec", "Writfold.Core.Policy.repin_ok_iff")),
    # repin: refused when nothing moved
    Mutant("repin-when-same", "policy/repin.rs",
           "        Pin::Same => Err(Refusal::Same),",
           "        Pin::Same => Ok(()),",
           ("Writfold.Core.Policy.repin_check_spec", "Writfold.Core.Policy.repin_ok_iff")),
    # repin: refused when the run pinned nothing
    Mutant("repin-when-unpinned", "policy/repin.rs",
           "        Pin::Unpinned => Err(Refusal::Unpinned),",
           "        Pin::Unpinned => Ok(()),",
           ("Writfold.Core.Policy.repin_check_spec", "Writfold.Core.Policy.repin_ok_iff")),
    # repin: a gate an open step owes must load to be adopted
    Mutant("repin-undefined-gate", "policy/repin.rs",
           "            if !loads {",
           "            if false {",
           ("Writfold.Core.Policy.repin_check_spec", "Writfold.Core.Policy.repin_ok_iff")),
    # repin: adopting a lock list never reopens a skipped step
    Mutant("repin-reopens-skip", "policy/repin.rs",
           "            if !keeps {",
           "            if false {",
           ("Writfold.Core.Policy.repin_check_spec", "Writfold.Core.Policy.repin_ok_iff")),
    # ---- end plan repin ----
    # ---- attached stores (18 November 2026) ----
    # store: the pin judges only a citation that names a revision
    Mutant("basis-ignores-rev", "store.rs",
           "    if declared && pinned && has_rev {",
           "    if declared && pinned {",
           ("Writfold.Core.Store.basis_pin_iff",)),
    # store: a clone that is behind is not evidence of loss
    Mutant("pinned-absent-gone", "store.rs",
           "        Commit::Absent => Verdict::Unverifiable,",
           "        Commit::Absent => Verdict::Gone,",
           ("Writfold.Core.Store.pinned_behind_unverifiable",)),
    # store: a commit no ref reaches is not fresh
    Mutant("pinned-unanchored-fresh", "store.rs",
           "        Commit::Unanchored => Verdict::Gone,",
           "        Commit::Unanchored => Verdict::Fresh,",
           ("Writfold.Core.Store.pinned_fresh_iff",
            "Writfold.Core.Store.pinned_unanchored_gone")),
    # store: other bytes at the pin are not the cited ones
    Mutant("pinned-other-bytes-fresh", "store.rs",
           "            AtPin::Cited => Verdict::Fresh,\n            AtPin::Other | AtPin::Nothing => Verdict::Gone,",
           "            AtPin::Cited | AtPin::Other => Verdict::Fresh,\n            AtPin::Nothing => Verdict::Gone,",
           ("Writfold.Core.Store.pinned_fresh_iff",
            "Writfold.Core.Store.pinned_other_bytes")),
    # store: a committed hint needs the declared origin
    Mutant("resolve-hint-any-origin", "store.rs",
           "    if matches!(hint, Candidate::Clone(true)) {",
           "    if matches!(hint, Candidate::Clone(_)) {",
           ("Writfold.Core.Store.resolve_committed_needs_origin",
            "Writfold.Core.Store.resolve_mismatch_iff")),
    # store: the map's clone is flagged when its origin differs
    Mutant("resolve-map-unflagged", "store.rs",
           "            flagged: !*origin,",
           "            flagged: false,",
           ("Writfold.Core.Store.resolve_map_wins",)),
    # store: search roots before committed hints
    Mutant("resolve-hint-before-search", "store.rs",
           "    if matches!(search, Candidate::Clone(true)) {\n        return Resolved::Found {\n            via: Via::SearchRoot,\n            flagged: false,\n        };\n    }\n    if matches!(hint, Candidate::Clone(true)) {\n        return Resolved::Found {\n            via: Via::Hint,",
           "    if matches!(hint, Candidate::Clone(true)) {\n        return Resolved::Found {\n            via: Via::Hint,\n            flagged: false,\n        };\n    }\n    if matches!(search, Candidate::Clone(true)) {\n        return Resolved::Found {\n            via: Via::SearchRoot,",
           ("Writfold.Core.Store.resolve_search_before_hint",)),
    # store: an artifact needs a full commit ID
    Mutant("artifact-short-rev-admitted", "store.rs",
           "    if !full_rev {\n",
           "    if !full_rev && false {\n",
           ("Writfold.Core.Store.artifact_admit_iff", "Writfold.Core.Store.artifact_short_rev")),
    # store: an unanchored commit is refused, never admitted
    Mutant("artifact-unanchored-admitted", "store.rs",
           "        Commit::Unanchored => Artifact::Refuse(Refusal::Unanchored),",
           "        Commit::Unanchored => Artifact::Admit,",
           ("Writfold.Core.Store.artifact_admit_iff", "Writfold.Core.Store.artifact_admit_reads_fresh", "Writfold.Core.Store.artifact_unanchored")),
    # store: the declaration is checked before the clone
    Mutant("artifact-found-before-declared", "store.rs",
           "    if !declared {\n        return Artifact::Refuse(Refusal::Undeclared);\n    }\n    if !found {\n        return Artifact::Refuse(Refusal::NotLocal);\n    }",
           "    if !found {\n        return Artifact::Refuse(Refusal::NotLocal);\n    }\n    if !declared {\n        return Artifact::Refuse(Refusal::Undeclared);\n    }",
           ("Writfold.Core.Store.artifact_undeclared",)),
    # store: a missing commit says fetch, not push
    Mutant("artifact-absent-as-unanchored", "store.rs",
           "        Commit::Absent => Artifact::Refuse(Refusal::NoCommit),",
           "        Commit::Absent => Artifact::Refuse(Refusal::Unanchored),",
           ("Writfold.Core.Store.artifact_no_commit",)),
    # store: an alias of two records lists the directory under neither
    Mutant("claim-two-listed", "store.rs",
           "    if aliased == 1 {\n",
           "    if aliased >= 1 {\n",
           ("Writfold.Core.Store.claim_listed_iff", "Writfold.Core.Store.claim_ambiguous_iff",
            "Writfold.Core.Conform.claim_implements")),
    # store: a subject that names no record lists nothing
    Mutant("claim-unknown-listed", "store.rs",
           "    } else if aliased == 0 {\n        Claim::Unknown\n",
           "    } else if aliased == 0 {\n        Claim::Listed\n",
           ("Writfold.Core.Store.claim_listed_iff", "Writfold.Core.Store.claim_unknown_iff",
            "Writfold.Core.Conform.claim_implements")),
    # store: a shared alias never hides a record's own ID
    Mutant("claim-alias-hides-id", "store.rs",
           "    if exact {\n        return Claim::Listed;\n",
           "    if exact && aliased < 2 {\n        return Claim::Listed;\n",
           ("Writfold.Core.Store.claim_exact_wins", "Writfold.Core.Store.claim_listed_iff", "Writfold.Core.Store.claim_ambiguous_iff",
            "Writfold.Core.Conform.claim_implements")),
    # store: nothing is listed from a repository that is not a declared store
    Mutant("claim-any-repository", "store.rs",
           "    if !attached {\n",
           "    if !attached && false {\n",
           ("Writfold.Core.Store.claim_needs_store", "Writfold.Core.Store.claim_listed_iff", "Writfold.Core.Store.claim_ambiguous_iff", "Writfold.Core.Store.claim_unknown_iff",
            "Writfold.Core.Conform.claim_implements")),
    # store: an uncommitted snapshot is never cited
    Mutant("snapshot-uncommitted-recorded", "store.rs",
           '        (Commit::Absent, _) | (_, AtPin::Nothing) => Snapshot::Withhold(Withheld::NotCommitted),\n        (_, AtPin::Other) => Snapshot::Withhold(Withheld::OtherBytes),\n        (Commit::Unanchored, AtPin::Cited) => Snapshot::Withhold(Withheld::Unanchored),\n        (Commit::Anchored, AtPin::Cited) => Snapshot::Record,\n',
           '        (Commit::Absent, _) => Snapshot::Withhold(Withheld::NotCommitted),\n        (_, AtPin::Other) => Snapshot::Withhold(Withheld::OtherBytes),\n        (Commit::Unanchored, AtPin::Cited | AtPin::Nothing) => Snapshot::Withhold(Withheld::Unanchored),\n        (Commit::Anchored, AtPin::Cited | AtPin::Nothing) => Snapshot::Record,\n',
           ("Writfold.Core.Store.snapshot_record_iff", "Writfold.Core.Store.snapshot_record_is_fresh", "Writfold.Core.Store.snapshot_uncommitted_withheld", "Writfold.Core.Store.snapshot_order", "Writfold.Core.Store.snapshot_stage_iff")),
    # store: a snapshot no ref reaches is not recorded
    Mutant("snapshot-unanchored-recorded", "store.rs",
           '        (Commit::Unanchored, AtPin::Cited) => Snapshot::Withhold(Withheld::Unanchored),\n',
           '        (Commit::Unanchored, AtPin::Cited) => Snapshot::Record,\n',
           ("Writfold.Core.Store.snapshot_record_iff", "Writfold.Core.Store.snapshot_record_is_fresh", "Writfold.Core.Store.snapshot_order")),
    # store: a snapshot whose committed bytes differ is not recorded
    Mutant("snapshot-other-bytes-recorded", "store.rs",
           '        (_, AtPin::Other) => Snapshot::Withhold(Withheld::OtherBytes),\n',
           '        (Commit::Anchored, AtPin::Other) => Snapshot::Record,\n        (_, AtPin::Other) => Snapshot::Withhold(Withheld::OtherBytes),\n',
           ("Writfold.Core.Store.snapshot_record_iff", "Writfold.Core.Store.snapshot_record_is_fresh", "Writfold.Core.Store.snapshot_order")),
    # store: a snapshot is kept only in a pinned store
    Mutant("snapshot-head-store", "store.rs",
           '    if !facts.pinned {\n',
           '    if !facts.pinned && false {\n',
           ("Writfold.Core.Store.snapshot_record_iff", "Writfold.Core.Store.snapshot_order", "Writfold.Core.Store.snapshot_stage_iff")),
    # store: bytes that no longer match their provenance are not recorded
    Mutant("snapshot-damaged-recorded", "store.rs",
           '    if !facts.intact {\n',
           '    if !facts.intact && false {\n',
           ("Writfold.Core.Store.snapshot_record_iff", "Writfold.Core.Store.snapshot_order", "Writfold.Core.Store.snapshot_stage_iff")),
    # store: a status that embeds nothing takes no snapshot
    Mutant("snapshot-any-status", "store.rs",
           '    if !facts.embeds {\n',
           '    if !facts.embeds && false {\n',
           ("Writfold.Core.Store.snapshot_record_iff", "Writfold.Core.Store.snapshot_order", "Writfold.Core.Store.snapshot_stage_iff")),
    # store: a head-judged store is named before a missing clone
    Mutant("snapshot-order-swapped", "store.rs",
           '    if !facts.pinned {\n        return Snapshot::Withhold(Withheld::NotPinned);\n    }\n    if !facts.local {\n        return Snapshot::Withhold(Withheld::NotLocal);\n    }\n',
           '    if !facts.local {\n        return Snapshot::Withhold(Withheld::NotLocal);\n    }\n    if !facts.pinned {\n        return Snapshot::Withhold(Withheld::NotPinned);\n    }\n',
           ("Writfold.Core.Store.snapshot_order",)),
    # bind: a look recorded for another item never answers an item that wants its own
    Mutant("own-accepts-other", "bind.rs",
           "            Bound::Named | Bound::This => true,\n            Bound::Other | Bound::Unbound => false,",
           "            Bound::Named | Bound::This | Bound::Other => true,\n            Bound::Unbound => false,",
           ("Writfold.Core.Bind.answers_spec",)),
    # bind: only a named gate answers an item that names its evidence
    Mutant("named-accepts-this", "bind.rs",
           "            Bound::Named => true,\n            Bound::This | Bound::Other | Bound::Unbound => false,",
           "            Bound::Named | Bound::This => true,\n            Bound::Other | Bound::Unbound => false,",
           ("Writfold.Core.Bind.answers_spec",)),
    # bind: an ungrounded reference never answers
    Mutant("answered-ignores-grounded", "bind.rs",
           "        if refs[at].grounded && answers(need, refs[at].bound) {",
           "        if answers(need, refs[at].bound) {",
           ("Writfold.Core.Bind.answered_from_loop_spec",)),
    # bind: answered searches every cited reference, from the first
    Mutant("answered-skips-first", "bind.rs",
           "    answered_from(need, refs, 0)",
           "    answered_from(need, refs, 1)",
           ("Writfold.Core.Bind.answered_spec",)),
    # bind (law P, #231): the gate's default of own evidence is read
    Mutant("default-ignored", "bind.rs",
           "    } else if default_own {\n        Need::Own",
           "    } else if default_own {\n        Need::Any",
           ("Writfold.Core.Bind.need_spec",)),
    # bind (law P): the default never loosens an item that names its evidence
    Mutant("default-loosens-named", "bind.rs",
           "    } else if named {\n        Need::Named",
           "    } else if named && !default_own {\n        Need::Named",
           ("Writfold.Core.Bind.need_spec",)),
    # bind (law P): made for another item wins over being named
    Mutant("other-is-named", "bind.rs",
           "        For::Other => Bound::Other,",
           "        For::Other => {\n            if names {\n                Bound::Named\n            } else {\n                Bound::Other\n            }\n        }",
           ("Writfold.Core.Bind.relate_spec",)),
    # bind (law P): a check is answered only when the checklist takes checks
    Mutant("takes-ignored", "bind.rs",
           "        Issuer::Check => allowed.check,",
           "        Issuer::Check => true,",
           ("Writfold.Core.Bind.takes_spec",)),
    # bind (law P): a look is never read as a check
    Mutant("look-read-as-check", "bind.rs",
           "        Issuer::Look => allowed.look,",
           "        Issuer::Look => allowed.check,",
           ("Writfold.Core.Bind.takes_spec",)),
    # bind (law P): an untaken issuer never answers
    Mutant("answered-under-ignores-takes", "bind.rs",
           "        if r.grounded && takes(allowed, r.issuer) && answers(need, r.bound) {",
           "        if r.grounded && (takes(allowed, r.issuer) || true) && answers(need, r.bound) {",
           ("Writfold.Core.Bind.answered_under_loop_spec",)),
    # bind: an unanswered supported row is stale
    Mutant("item-under-ignores-answer", "bind.rs",
           "            if answered {\n                base",
           "            if true {\n                base",
           ("Writfold.Core.Bind.item_under_spec",)),
    # pin: an unreadable pin never holds
    Mutant("holds-skips-unreadable", "pin.rs",
           "            Pin::Held => {}\n            Pin::Moved | Pin::Aged | Pin::Unreadable => return false,",
           "            Pin::Held | Pin::Unreadable => {}\n            Pin::Moved | Pin::Aged => return false,",
           ("Writfold.Core.Pin.holds_from_loop_spec",)),
    # claims (#189): a bare block fails by itself
    Mutant("bare-passes", "claims.rs",
           "        Block::Bare => true,",
           "        Block::Bare => false,",
           ("Writfold.Core.Claims.fails_spec",)),
    # claims: an unverifiable citation cannot be told
    Mutant("unverifiable-passes", "claims.rs",
           "        Block::Cited(standing) => matches!(standing, Standing::Unverifiable),",
           "        Block::Cited(_) => false,",
           ("Writfold.Core.Claims.unsure_spec",)),
    # claims: nothing to account for is never a pass
    Mutant("empty-passes", "claims.rs",
           "        return Outcome::Unknown;",
           "        return Outcome::Pass;",
           ("Writfold.Core.Claims.accounted_spec",)),
    # claims: below the minimum, never a pass
    Mutant("min-ignored", "claims.rs",
           "    if tokens < min {",
           "    if false {",
           ("Writfold.Core.Claims.cited_spec",)),
    # outbound (#187): an opaque program is unclassified
    Mutant("opaque-passes", "delivery/outbound.rs",
           "        Class::Opaque => left_over(policy),",
           "        Class::Opaque => Decision::Pass,",
           ("Writfold.Core.Delivery.contribution_spec",)),
    # outbound: a local command never refuses
    Mutant("local-refuses", "delivery/outbound.rs",
           "        Class::Local => Decision::Pass,",
           "        Class::Local => Decision::Deny,",
           ("Writfold.Core.Delivery.contribution_spec",)),
    # outbound: the policy decides what an unclassified call gets
    Mutant("unclassified-ignores-policy", "delivery/outbound.rs",
           "        Unclassified::Deny => Decision::Deny,",
           "        Unclassified::Deny => Decision::Pass,",
           ("Writfold.Core.Delivery.left_over_spec",)),
    # outbound: every member is looked at, the last included
    Mutant("outbound-skips-last", "delivery/outbound.rs",
           "    while index < classes.len() {",
           "    while index + 1 < classes.len() {",
           ("Writfold.Core.Delivery.outbound_loop_spec",)),
    # site (#184): an undecided event under deny is denied
    Mutant("site-undecided-passes-closed", "site.rs",
           "            Posture::Deny => Decision::Deny,",
           "            Posture::Deny => Decision::Pass,",
           ("Writfold.Core.Site.decide_spec",)),
    # site: a posture never overrides a judged decision
    Mutant("site-posture-overrides-judged", "site.rs",
           "        Basis::Judged(decided) => decided,",
           "        Basis::Judged(_) => Decision::Pass,",
           ("Writfold.Core.Site.decide_spec",)),
    # site: the stricter posture reads both sides
    Mutant("site-stricter-takes-first", "site.rs",
           "    if matches!(a, Posture::Deny) || matches!(b, Posture::Deny) {",
           "    if matches!(a, Posture::Deny) {",
           ("Writfold.Core.Site.stricter_spec",)),
    # guard: a stop rule in audit (#508) joins nothing and spends nothing
    Mutant("stop-audit-blocks", "guard.rs", "        Mode::Audit => others,", "        Mode::Audit => others || here,",
           ("Writfold.Core.StopAudit.stop_audit_never_blocks",
            "Writfold.Core.StopAudit.stop_audit_changes_no_other_rule", "Writfold.Core.StopAudit.stop_join_spec")),
    Mutant("stop-audit-spends-limit", "guard.rs", "        Mode::Audit => blocked,", "        Mode::Audit => blocked + 1,",
           ("Writfold.Core.StopAudit.stop_audit_spends_nothing", "Writfold.Core.StopAudit.stop_spend_spec")),
    Mutant("stop-audit-masks-enforcing", "guard.rs", "        Mode::Audit => others,", "        Mode::Audit => false,",
           ("Writfold.Core.StopAudit.stop_audit_changes_no_other_rule", "Writfold.Core.StopAudit.stop_join_spec")),
    # site: a blocking stop rule stops at its limit
    Mutant("block-ignores-limit", "site.rs",
           "    unmet && blocked < limit",
           "    unmet",
           ("Writfold.Core.Site.block_again_spec",)),
    # pin: every pin is looked at, the first included
    Mutant("holds-skips-first", "pin.rs",
           "    holds_from(pins, 0)",
           "    holds_from(pins, 1)",
           ("Writfold.Core.Pin.holds_spec",)),
    # Required age is independent of the premise vector (#432).
    Mutant("receipt-missing-as-never", "receipt.rs",
           "        _ => Pin::Unreadable,", "        _ => Pin::Held,",
           ("Writfold.Core.Pin.time_pin_exact",)),
    Mutant("receipt-skip-required", "receipt.rs",
           "if !required {", "if true {",
           ("Writfold.Core.Pin.time_pin_exact",)),
    Mutant("receipt-reject-live", "receipt.rs",
           "=> timed(l, at, t),", "=> Pin::Aged,",
           ("Writfold.Core.Pin.time_pin_exact",)),
    Mutant("eligible-without-time", "receipt.rs",
           "e.same_scope && matches!(age, Pin::Held)", "e.same_scope",
           ("Writfold.Core.GatePremise.eligible_spec",)),
    # pin: a catalog default lifetime ages like a token's own
    Mutant("timed-default-never-ages", "pin.rs",
           "        Lifetime::Immutable | Lifetime::Never => Pin::Held,\n        Lifetime::Token(ttl) | Lifetime::Default(ttl) => {",
           "        Lifetime::Immutable | Lifetime::Never | Lifetime::Default(_) => Pin::Held,\n        Lifetime::Token(ttl) => {",
           ("Writfold.Core.Pin.timed_spec",)),
    # pin: a negative look's pins decide whether it still found nothing
    Mutant("nothing-found-ignores-pins", "pin.rs",
           "        Status::NoData | Status::NotFound => holds(pins),",
           "        Status::NoData | Status::NotFound => true,",
           ("Writfold.Core.Pin.nothing_found_spec",)),
    # pin: pins never make a receipt about other bytes current
    Mutant("current-under-ignores-about", "pin.rs",
           "    about && holds(pins)",
           "    holds(pins)",
           ("Writfold.Core.Pin.current_under_spec",)),
    # record revisions (#256): a present revision that cannot be read is no verdict (law A)
    Mutant("cited-revision-unread-fresh", "revision.rs",
           "        Some(Some(true)) => match pinned {\n            Pin::Held => Verdict::Fresh,\n            Pin::Moved => Verdict::Changed,\n            Pin::Aged | Pin::Unreadable => Verdict::Unverifiable,\n",
           "        Some(Some(true)) => match pinned {\n            Pin::Held => Verdict::Fresh,\n            Pin::Moved => Verdict::Changed,\n            Pin::Aged | Pin::Unreadable => Verdict::Fresh,\n",
           ("Writfold.Core.Revision.cited_spec",)),
    Mutant("cited-revision-unread-changed", "revision.rs",
           "        Some(Some(true)) => match pinned {\n            Pin::Held => Verdict::Fresh,\n            Pin::Moved => Verdict::Changed,\n            Pin::Aged | Pin::Unreadable => Verdict::Unverifiable,\n",
           "        Some(Some(true)) => match pinned {\n            Pin::Held => Verdict::Fresh,\n            Pin::Moved => Verdict::Changed,\n            Pin::Aged | Pin::Unreadable => Verdict::Changed,\n",
           ("Writfold.Core.Revision.cited_spec",)),
    # record revisions: a moved revision is never fresh
    Mutant("cited-moved-fresh", "revision.rs",
           "        Some(Some(true)) => match pinned {\n            Pin::Held => Verdict::Fresh,\n            Pin::Moved => Verdict::Changed,\n            Pin::Aged | Pin::Unreadable => Verdict::Unverifiable,\n",
           "        Some(Some(true)) => match pinned {\n            Pin::Held => Verdict::Fresh,\n            Pin::Moved => Verdict::Fresh,\n            Pin::Aged | Pin::Unreadable => Verdict::Unverifiable,\n",
           ("Writfold.Core.Revision.cited_spec",)),
    # record revisions: away from the cited state the state decides, not the pin
    Mutant("cited-pin-hides-state", "revision.rs",
           "        Some(Some(true)) => match pinned {\n",
           "        Some(Some(_)) => match pinned {\n",
           ("Writfold.Core.Revision.cited_spec",)),
    # record revisions: a reading that cannot be told is never current (law T)
    Mutant("current-unknown-met", "revision.rs",
           "        Verdict::Unverifiable | Verdict::Marked | Verdict::Due => Fact::Unknown,\n",
           "        Verdict::Unverifiable | Verdict::Marked | Verdict::Due => Fact::Met,\n",
           ("Writfold.Core.Revision.current_spec",)),
    # record revisions: a revision not in the clone is unresolved (law R)
    Mutant("old-unresolved-earlier", "revision.rs",
           "            } else {\n                Old::Unresolved\n",
           "            } else {\n                Old::Earlier\n",
           ("Writfold.Core.Revision.old_spec",)),
    # record revisions: the present file never stands in for a moved revision
    Mutant("old-moved-here", "revision.rs",
           "        Pin::Held => Old::Here,\n        Pin::Moved | Pin::Aged | Pin::Unreadable => {\n",
           "        Pin::Held | Pin::Moved => Old::Here,\n        Pin::Aged | Pin::Unreadable => {\n",
           ("Writfold.Core.Revision.old_spec",)),
    # replacement chains (#256): a gap is never a resolved link (law U)
    Mutant("hop-gap-judged", "revision.rs",
           "        Hop::One => Member::Judged,\n        Hop::Missing | Hop::Branch | Hop::Revisit | Hop::Cut => Member::Remainder,\n",
           "        Hop::One | Hop::Missing => Member::Judged,\n        Hop::Branch | Hop::Revisit | Hop::Cut => Member::Remainder,\n",
           ("Writfold.Core.Revision.hop_spec",)),
    # replacement chains: a chain with a link left over tells no successor
    Mutant("successor-skips-whole", "revision.rs",
           "    } else if whole(links) {\n",
           "    } else if !links.is_empty() {\n",
           ("Writfold.Core.Revision.successor_spec",)),
    # replacement chains: a broken chain never revives the replaced record
    Mutant("successor-broken-itself", "revision.rs",
           "    if links.is_empty() {\n        Successor::Itself\n",
           "    if links.is_empty() || !whole(links) {\n        Successor::Itself\n",
           ("Writfold.Core.Revision.successor_spec",)),
    # premise pins (#257): an unresolved premise is unreadable, never held
    Mutant("revision-unresolved-held", "pin.rs",
           "        None => Pin::Unreadable,\n        Some(now) => {",
           "        None => Pin::Held,\n        Some(now) => {",
           ("Writfold.Core.Premise.revision_spec",)),
    # premise pins: an unresolved premise never claims the record moved (law R)
    Mutant("revision-unresolved-moved", "pin.rs",
           "        None => Pin::Unreadable,\n        Some(now) => {",
           "        None => Pin::Moved,\n        Some(now) => {",
           ("Writfold.Core.Premise.revision_spec",)),
    # premise pins: an empty recorded revision never holds
    Mutant("revision-empty-holds", "pin.rs",
           "            if recorded.is_empty() {",
           "            if false {",
           ("Writfold.Core.Premise.revision_spec",)),
    # premise pins: other bytes are a move
    Mutant("revision-other-holds", "pin.rs",
           "                Pin::Held\n            } else {\n                Pin::Moved\n            }",
           "                Pin::Held\n            } else {\n                Pin::Held\n            }",
           ("Writfold.Core.Premise.revision_spec",)),
    # premise pins: a done step reads stale when a premise does not hold
    Mutant("premise-stale-ignores-premises", "plan/premise.rs",
           "    node.done && !current_under(all_met(met), premises)",
           "    node.done && !current_under(all_met(met), &[])",
           ("Writfold.Core.Premise.stale_spec",)),
    # premise pins: declaring premises never drops the gates
    Mutant("premise-stale-ignores-gates", "plan/premise.rs",
           "    node.done && !current_under(all_met(met), premises)",
           "    node.done && !current_under(true, premises)",
           ("Writfold.Core.Premise.stale_spec",)),
    # premise pins: an earlier round is history, premises or not
    Mutant("premise-stale-revives-superseded", "plan/premise.rs",
           "    if superseded {\n        return false;",
           "    if false {\n        return false;",
           ("Writfold.Core.Premise.stale_spec",)),
    # premise pins: only a done step reads stale
    Mutant("premise-stale-undone", "plan/premise.rs",
           "    node.done && !current_under(all_met(met), premises)",
           "    !current_under(all_met(met), premises)",
           ("Writfold.Core.Premise.stale_spec",)),
    # premise adoption (#327): an adoption applies to the step and record it names only
    Mutant("adopt-every-step", "plan/adopt.rs",
           "    same(&adoption.step, step) && same(&adoption.record, record)",
           "    same(&adoption.record, record)",
           ("Writfold.Core.Adopt.rebind_is_local",)),
    # premise adoption: the newest adoption naming a premise is in force
    Mutant("adopt-in-force-oldest", "plan/adopt.rs",
           "            return Some(index);",
           "            return Some(0);",
           ("Writfold.Core.Adopt.in_force_loop_spec",)),
    # premise adoption: the completion's own reading is the recorded revision's
    Mutant("adopt-erases-recorded", "plan/adopt.rs",
           "            original,\n            now: revision(revised, present),",
           "            original: revision(revised, present),\n            now: revision(revised, present),",
           ("Writfold.Core.Adopt.read_spec", "Writfold.Core.Adopt.rebind_preserves_history")),
    # premise adoption: an adoption is not a pass (treated as a passing receipt)
    Mutant("adopt-passes", "plan/adopt.rs",
           "            now: revision(revised, present),",
           "            now: Pin::Held,",
           ("Writfold.Core.Adopt.read_spec", "Writfold.Core.Adopt.rebind_does_not_satisfy_gate",
            "Writfold.Core.Adopt.rebind_not_mechanical_evidence", "Writfold.Core.Adopt.rebind_preserves_history")),
    # premise adoption: a reading under an adoption says so
    Mutant("adopt-unmarked", "plan/adopt.rs",
           "            adopted: true,",
           "            adopted: false,",
           ("Writfold.Core.Adopt.read_spec", "Writfold.Core.Adopt.rebind_not_mechanical_evidence")),
    # premise adoption: a status read never adopts the latest revision silently
    Mutant("adopt-latest-on-read", "plan/adopt.rs",
           "            original,\n            now: original,",
           "            original,\n            now: if present.is_some() { Pin::Held } else { original },",
           ("Writfold.Core.Adopt.read_spec", "Writfold.Core.Adopt.rebind_not_mechanical_evidence",
            "Writfold.Core.Adopt.rebind_does_not_satisfy_gate", "Writfold.Core.Adopt.rebind_preserves_history")),
    # premise adoption: an unresolved target is refused
    Mutant("adopt-unresolved-accepted", "plan/adopt.rs",
           "        None => Err(Refusal::Unresolved),",
           "        None => Ok(()),",
           ("Writfold.Core.Adopt.check_spec", "Writfold.Core.Adopt.rebind_requires_resolved_selection",
            "Writfold.Core.Adopt.rebind_does_not_rewind")),
    # premise adoption: the revision adopted is the one the request names, not the latest
    Mutant("adopt-ignores-named", "plan/adopt.rs",
           "            if !named {\n                return Err(Refusal::NotNamed);\n            }\n",
           "",
           ("Writfold.Core.Adopt.check_spec", "Writfold.Core.Adopt.rebind_requires_resolved_selection",
            "Writfold.Core.Adopt.rebind_does_not_rewind")),
    # premise adoption: only a done step is adopted for, so the cursor never moves back
    Mutant("adopt-open-step", "plan/adopt.rs",
           "    if !node.done {\n        return Err(Refusal::NotDone);\n    }\n",
           "",
           ("Writfold.Core.Adopt.check_spec", "Writfold.Core.Adopt.rebind_does_not_rewind",
            "Writfold.Core.Adopt.rebind_requires_resolved_selection")),
    # gate premises (#326): a receipt decides only while every premise pin holds
    Mutant("gate-premise-drops-pins", "gate/premise.rs",
           "        same_scope: current_under(e.same_scope, pins),",
           "        same_scope: e.same_scope,",
           ("Writfold.Core.GatePremise.evidence_spec", "Writfold.Core.GatePremise.gate_premises_current")),
    # gate premises: an unresolved premise is never held (read as dropped from the set)
    Mutant("gate-premise-unresolved-dropped", "gate/premise.rs",
           "    } else {\n        revision(recorded, None)\n    }",
           "    } else {\n        Pin::Held\n    }",
           ("Writfold.Core.GatePremise.pin_spec", "Writfold.Core.GatePremise.gate_premise_unresolved")),
    # gate premises: a receipt recorded under another declared set is not about this definition
    Mutant("gate-premise-ignores-set", "gate/premise.rs",
           "        same_definition: e.same_definition && same_set,",
           "        same_definition: e.same_definition,",
           ("Writfold.Core.GatePremise.evidence_spec", "Writfold.Core.GatePremise.gate_premises_current",
            "Writfold.Core.GatePremise.gate_premise_set_bound")),
    # gate premises: held premises never stand in for the subject, run or content
    Mutant("gate-premise-accepts-on-premises", "gate/premise.rs",
           "        same_scope: current_under(e.same_scope, pins),",
           "        same_scope: current_under(true, pins),",
           ("Writfold.Core.GatePremise.evidence_spec", "Writfold.Core.GatePremise.gate_premises_current",
            "Writfold.Core.GatePremise.gate_premises_no_bypass",
            "Writfold.Core.GatePremise.gate_no_premises_refines")),
    # gate premises: a gate that declares none decides as before
    Mutant("gate-premise-absence-invalid", "gate/premise.rs",
           "        same_scope: current_under(e.same_scope, pins),",
           "        same_scope: !pins.is_empty() && current_under(e.same_scope, pins),",
           ("Writfold.Core.GatePremise.evidence_spec", "Writfold.Core.GatePremise.gate_premises_current",
            "Writfold.Core.GatePremise.gate_no_premises_refines")),
    # gate premises: a prefix of the declared set (a premise removed) is not the set
    Mutant("gate-premise-set-prefix", "gate/premise.rs",
           "    declared.len() == recorded.len() && crate::command::named(declared, recorded)",
           "    crate::command::named(declared, recorded)",
           ("Writfold.Core.GatePremise.same_set_spec",)),
    # the total theorems (no panic for any input) catch an out-of-bounds read
    Mutant("answered-reads-past-end", "bind.rs",
           "        if refs[at].grounded && answers(need, refs[at].bound) {",
           "        if refs[at + 1].grounded && answers(need, refs[at].bound) {",
           ("Writfold.Core.Bind.answered_from_loop_spec", "Writfold.Core.Bind.answered_from_total")),
    Mutant("holds-reads-past-end", "pin.rs",
           "        match pins[at] {",
           "        match pins[at + 1] {",
           ("Writfold.Core.Pin.holds_from_loop_spec", "Writfold.Core.Pin.holds_from_total")),
    # the total theorems of the four helpers rewritten with checked access
    # (docs/writfold/tauten-adoption.md) catch what their precondition specs
    # cannot: a read or an overflow outside the precondition
    # idle: a position past the end is read
    Mutant("newer-reads-past-end", "idle.rs",
           "        None => false,",
           "        None => stamps[i] > 0,",
           ("Writfold.Core.Idle.newer_total", "Writfold.Core.Idle.newer_past_end")),
    # recorded: an index past the end picks the last statement
    Mutant("better-past-end-underflows", "verdict/recorded.rs",
           "        None => return best,",
           "        None => return Some(recorded.len() - 1),",
           ("Writfold.Core.Recorded.better_total", "Writfold.Core.Recorded.better_past_end")),
    # scope: a `*` stretch from a cursor outside the pattern overflows
    Mutant("char-step-stretches-out", "scope.rs",
           "    if c.starred && c.at < pattern.len() && c.from < text.len() {",
           "    if c.starred {",
           ("Writfold.Core.Scope.char_step_total", "Writfold.Core.Scope.char_step_outside")),
    # scope: a `**` stretch from a cursor outside the path overflows
    Mutant("path-step-stretches-out", "scope.rs",
           "    if c.starred && c.at < wanted.len() && c.from < parts.len() {",
           "    if c.starred {",
           ("Writfold.Core.Scope.path_step_total", "Writfold.Core.Scope.path_step_outside")),
    # skips-last mutants for the loops whose theorems no mutant broke, added so
    # their functions can be tauten claims (docs/writfold/tauten-adoption.md)
    # checklist: one stale entry is enough, the last one too
    Mutant("any-stale-skips-last", "checklist.rs",
           "    while index < entries.len() {\n        if stale(&entries[index]) {",
           "    while index + 1 < entries.len() {\n        if stale(&entries[index]) {",
           ("Writfold.Core.Checklist.any_stale_loop_spec",)),
    # idle: the newest stamp may be the last one
    Mutant("newest-skips-last", "idle.rs",
           "    while i < stamps.len() {\n        if newer(stamps, best, i) {",
           "    while i + 1 < stamps.len() {\n        if newer(stamps, best, i) {",
           ("Writfold.Core.Idle.newest_loop_spec",)),
    # policy: an unpinned last gate counts
    Mutant("any-unpinned-skips-last", "policy.rs",
           "    while index < pins.len() {\n        if is_unpinned(&pins[index]) {",
           "    while index + 1 < pins.len() {\n        if is_unpinned(&pins[index]) {",
           ("Writfold.Core.Policy.any_unpinned_loop_spec",)),
    # policy: a waived last gate counts
    Mutant("any-waived-skips-last", "policy.rs",
           "    while index < met.len() {\n        if how_waived(&met[index]) {",
           "    while index + 1 < met.len() {\n        if how_waived(&met[index]) {",
           ("Writfold.Core.Policy.any_waived_loop_spec",)),
    # policy: an attested last gate counts
    Mutant("any-attested-skips-last", "policy.rs",
           "    while index < met.len() {\n        if how_attested(&met[index]) {",
           "    while index + 1 < met.len() {\n        if how_attested(&met[index]) {",
           ("Writfold.Core.Policy.any_attested_loop_spec",)),
    # policy: an open last step counts
    Mutant("any-open-skips-last", "policy.rs",
           "    while index < closes.len() {\n        if is_open(&closes[index]) {",
           "    while index + 1 < closes.len() {\n        if is_open(&closes[index]) {",
           ("Writfold.Core.Policy.any_open_loop_spec",)),
    # policy: the last step must have passed too
    # law T: a skipped step is never a clean close
    Mutant("passed-ignores-skip", "policy.rs",
           "        if !is_passed(&closes[index]) {",
           "        if !is_passed(&closes[index]) && !matches!(closes[index], Close::Skipped) {",
           ("Writfold.Core.Policy.all_passed_loop_spec",)),
    # rounds (#102): a spent loop reports, never asks for another round
    Mutant("next-spent-again", "plan/round.rs",
           "        Exit::Spent => owed_or(met, judged, Next::Report),",
           "        Exit::Spent => owed_or(met, judged, Next::Again),",
           ("Writfold.Core.Round.next_spec",)),
    Mutant("all-passed-skips-last", "policy.rs",
           "    while index < closes.len() {\n        if !is_passed(&closes[index]) {",
           "    while index + 1 < closes.len() {\n        if !is_passed(&closes[index]) {",
           ("Writfold.Core.Policy.all_passed_loop_spec",)),
    # recorded: the last recorded statement is a candidate
    Mutant("best-recorded-skips-last", "verdict/recorded.rs",
           "    while index < recorded.len() {\n        best = better(recorded, best, index);",
           "    while index + 1 < recorded.len() {\n        best = better(recorded, best, index);",
           ("Writfold.Core.Recorded.best_recorded_loop_spec",)),
    # #331 law V over a whole vocabulary: a parent named but not declared is reported
    Mutant("wf-parent-exists-omitted", "ontology.rs",
           "        Fault::ParentUndeclared(_, p) => kinds_any(v, f) && count_kinds(v, p) == 0,",
           "        Fault::ParentUndeclared(_, p) => kinds_any(v, f) && count_kinds(v, p) < 2,",
           ("Writfold.Core.Ontology.bad_spec",)),
    # a name declared twice is reported
    Mutant("wf-duplicate-name-ignored", "ontology.rs",
           "        Fault::KindTwice(n) => 1 < count_kinds(v, n),",
           "        Fault::KindTwice(n) => 2 < count_kinds(v, n),",
           ("Writfold.Core.Ontology.bad_spec",)),
    # the climb up the parents spends all its fuel before it calls a chain broken
    Mutant("wf-cycle-one-early", "ontology/search.rs",
           "        if fuel == 0 {\n            return (found, false);",
           "        if fuel <= 1 {\n            return (found, false);",
           ("Writfold.Core.Ontology.climb_loop_spec",)),
    # bounds the wrong way round are a fault
    Mutant("wf-inverted-bound-accepted", "ontology.rs",
           "                Some(high) => *high < *low,",
           "                Some(high) => *high < *low && *low < *high,",
           ("Writfold.Core.Ontology.inverted_spec",)),
    # a lifecycle conflict with a kind above that has a parent itself is kept
    Mutant("wf-inherited-conflict-lost", "ontology/search.rs",
           "        if e.name == a && differ(life, e.lifecycle) && climb(v, k, a).0 {",
           "        if e.name == a && differ(life, e.lifecycle) && climb(v, k, a).0 && e.parent.is_none() {",
           ("Writfold.Core.Ontology.conflict_any_loop_spec",)),
    # an edge out of a final state is a fault
    Mutant("wf-edge-from-final-accepted", "ontology.rs",
           "            d.name == l && listed(d, a, b) && 0 < count_id(&d.finals, a)",
           "            d.name == l && listed(d, a, b) && 0 < count_id(&d.finals, b)",
           ("Writfold.Core.Ontology.life_hit_spec",)),
    # a [needs] key that is no edge is a fault
    Mutant("wf-needs-not-edge-ignored", "ontology.rs",
           "            d.name == l && 0 < count_pair(&d.needs, a, b) && !listed(d, a, b)",
           "            d.name == l && 1 < count_pair(&d.needs, a, b) && !listed(d, a, b)",
           ("Writfold.Core.Ontology.life_hit_spec",)),
    # a vocabulary that did not read whole is never well formed
    Mutant("wf-unread-is-success", "ontology.rs",
           "        Fact::Unknown => Fact::Unknown,",
           "        Fact::Unknown => Fact::Met,",
           ("Writfold.Core.Ontology.well_formed_spec",)),
    # #331: one mutant per function of the well-formedness checker
    Mutant('wf-count-id-inverted', 'ontology/search.rs',
           '        if xs[i] == x {',
           '        if xs[i] != x {',
           ('Writfold.Core.Ontology.count_id_loop_spec',)),
    Mutant('wf-count-pair-half', 'ontology/search.rs',
           '        if xs[i].0 == a && xs[i].1 == b {',
           '        if xs[i].0 == a && xs[i].1 >= b {',
           ('Writfold.Core.Ontology.count_pair_loop_spec',)),
    Mutant('wf-count-keys-inverted', 'ontology/search.rs',
           '        if fields[i].key == key {',
           '        if fields[i].key != key {',
           ('Writfold.Core.Ontology.count_keys_loop_spec',)),
    Mutant('wf-count-kinds-inverted', 'ontology/search.rs',
           '        if v.kinds[i].name == name {',
           '        if v.kinds[i].name != name {',
           ('Writfold.Core.Ontology.count_kinds_loop_spec',)),
    Mutant('wf-count-relations-inverted', 'ontology/search.rs',
           '        if v.relations[i].name == name {',
           '        if v.relations[i].name != name {',
           ('Writfold.Core.Ontology.count_relations_loop_spec',)),
    Mutant('wf-count-lifes-inverted', 'ontology/search.rs',
           '        if v.lifecycles[i].name == name {',
           '        if v.lifecycles[i].name != name {',
           ('Writfold.Core.Ontology.count_lifes_loop_spec',)),
    Mutant('wf-kinds-any-inverted', 'ontology/search.rs',
           '        if kind_hit(v, &v.kinds[i], f) {',
           '        if !kind_hit(v, &v.kinds[i], f) {',
           ('Writfold.Core.Ontology.kinds_any_loop_spec',)),
    Mutant('wf-relations-any-inverted', 'ontology/search.rs',
           '        if relation_hit(&v.relations[i], f) {',
           '        if !relation_hit(&v.relations[i], f) {',
           ('Writfold.Core.Ontology.relations_any_loop_spec',)),
    Mutant('wf-lifes-any-inverted', 'ontology/search.rs',
           '        if life_hit(&v.lifecycles[i], f) {',
           '        if !life_hit(&v.lifecycles[i], f) {',
           ('Writfold.Core.Ontology.lifes_any_loop_spec',)),
    Mutant('wf-fields-any-inverted', 'ontology/search.rs',
           '        if field_hit(&fields[i], f) {',
           '        if !field_hit(&fields[i], f) {',
           ('Writfold.Core.Ontology.fields_any_loop_spec',)),
    Mutant('wf-up-rootless-unread', 'ontology/search.rs',
           '                Some(p) => Up::Parent(p),\n                None => Up::Root,',
           '                Some(p) => Up::Parent(p),\n                None => Up::Unread,',
           ('Writfold.Core.Ontology.up_loop_spec',)),
    Mutant('wf-differ-same', 'ontology.rs',
           '            Some(y) => x != y,',
           '            Some(y) => x == y,',
           ('Writfold.Core.Ontology.differ_spec',)),
    Mutant('wf-key-once-is-twice', 'ontology.rs',
           '1 < count_keys(&d.fields, key)',
           '0 < count_keys(&d.fields, key)',
           ('Writfold.Core.Ontology.kind_hit_spec',)),
    Mutant('wf-enum-empty-inverted', 'ontology.rs',
           'matches!(g.shape, Shape::OneOf) && g.words.is_empty()',
           'matches!(g.shape, Shape::OneOf) && !g.words.is_empty()',
           ('Writfold.Core.Ontology.field_hit_spec',)),
    Mutant('wf-end-count-none-one', 'ontology.rs',
           '        Some(ends) => count_id(ends, n),\n        None => 0,',
           '        Some(ends) => count_id(ends, n),\n        None => 1,',
           ('Writfold.Core.Ontology.end_count_spec',)),
    Mutant('wf-end-empty-inverted', 'ontology.rs',
           '        Some(ends) => ends.is_empty(),',
           '        Some(ends) => !ends.is_empty(),',
           ('Writfold.Core.Ontology.end_empty_spec',)),
    Mutant('wf-end-empty-src-only', 'ontology.rs',
           '(end_empty(&d.src) || end_empty(&d.dst))',
           '(end_empty(&d.src) || end_empty(&d.src))',
           ('Writfold.Core.Ontology.relation_hit_spec',)),
    Mutant('wf-listed-edges-only', 'ontology.rs',
           '    0 < count_pair(&d.edges, a, b) || 0 < count_pair(&d.past, a, b)',
           '    0 < count_pair(&d.edges, a, b) || 0 < count_pair(&d.edges, a, b)',
           ('Writfold.Core.Ontology.listed_spec',)),
    Mutant('wf-keep-unjudged', 'ontology/candidates.rs',
           '    if bad(v, f) && out.len() < usize::MAX {',
           '    if (bad(v, f) || out.is_empty()) && out.len() < usize::MAX {',
           ('Writfold.Core.Ontology.keep_spec',)),
    Mutant('wf-check-relations-first', 'ontology/candidates.rs',
           '    let out = relations_faults(v, out);\n    lifes_faults(v, out)',
           '    let out = lifes_faults(v, out);\n    relations_faults(v, out)',
           ('Writfold.Core.Ontology.check_spec',)),
    Mutant('wf-kinds-faults-first-only', 'ontology/candidates.rs',
           '        out = kind_faults(v, &v.kinds[i], out);',
           '        out = kind_faults(v, &v.kinds[0], out);',
           ('Writfold.Core.Ontology.kinds_faults_loop_spec',)),
    Mutant('wf-conflict-faults-first-only', 'ontology/candidates.rs',
           'Fault::LifeConflict(k, v.kinds[i].name)',
           'Fault::LifeConflict(k, v.kinds[0].name)',
           ('Writfold.Core.Ontology.conflict_faults_loop_spec',)),
    Mutant('wf-fields-faults-first-only', 'ontology/candidates.rs',
           '        out = field_faults(v, k, &fields[i], out);',
           '        out = field_faults(v, k, &fields[0], out);',
           ('Writfold.Core.Ontology.fields_faults_loop_spec',)),
    Mutant('wf-words-faults-first-only', 'ontology/candidates.rs',
           'Fault::EnumTwice(k, key, words[i])',
           'Fault::EnumTwice(k, key, words[0])',
           ('Writfold.Core.Ontology.words_faults_loop_spec',)),
    Mutant('wf-relations-faults-first-only', 'ontology/candidates.rs',
           '        out = relation_faults(v, &v.relations[i], out);',
           '        out = relation_faults(v, &v.relations[0], out);',
           ('Writfold.Core.Ontology.relations_faults_loop_spec',)),
    Mutant('wf-ends-faults-first-only', 'ontology/candidates.rs',
           'Fault::EndTwice(r, ends[i])',
           'Fault::EndTwice(r, ends[0])',
           ('Writfold.Core.Ontology.ends_faults_loop_spec',)),
    Mutant('wf-lifes-faults-first-only', 'ontology/candidates.rs',
           '        out = life_faults(v, &v.lifecycles[i], out);',
           '        out = life_faults(v, &v.lifecycles[0], out);',
           ('Writfold.Core.Ontology.lifes_faults_loop_spec',)),
    Mutant('wf-states-faults-first-only', 'ontology/candidates.rs',
           'Fault::StateTwice(l, states[i])',
           'Fault::StateTwice(l, states[0])',
           ('Writfold.Core.Ontology.states_faults_loop_spec',)),
    Mutant('wf-edge-twice-reversed', 'ontology/candidates.rs',
           'Fault::EdgeTwice(l, edge.0, edge.1)',
           'Fault::EdgeTwice(l, edge.1, edge.0)',
           ('Writfold.Core.Ontology.edges_faults_loop_spec',)),
    Mutant('wf-edge-self-to', 'ontology/candidates.rs',
           'Fault::EdgeSelf(l, edges[i].0)',
           'Fault::EdgeSelf(l, edges[i].1)',
           ('Writfold.Core.Ontology.selfs_faults_loop_spec',)),
    Mutant('wf-finals-faults-first-only', 'ontology/candidates.rs',
           'Fault::FinalTwice(l, finals[i])',
           'Fault::FinalTwice(l, finals[0])',
           ('Writfold.Core.Ontology.finals_faults_loop_spec',)),
    Mutant('wf-needs-reversed', 'ontology/candidates.rs',
           'Fault::NeedsNotEdge(l, edge.0, edge.1)',
           'Fault::NeedsNotEdge(l, edge.1, edge.0)',
           ('Writfold.Core.Ontology.needs_faults_loop_spec',)),
    Mutant('wf-kind-chain-unasked', 'ontology/candidates.rs',
           '    let out = keep(v, Fault::ChainBroken(d.name), out);',
           '    let out = keep(v, Fault::KindTwice(d.name), out);',
           ('Writfold.Core.Ontology.kind_faults_spec',)),
    Mutant('wf-field-enum-empty-unasked', 'ontology/candidates.rs',
           '    let out = keep(v, Fault::EnumEmpty(k, g.key), out);',
           '    let out = keep(v, Fault::KeyTwice(k, g.key), out);',
           ('Writfold.Core.Ontology.field_faults_spec',)),
    Mutant('wf-relation-end-empty-unasked', 'ontology/candidates.rs',
           '    let out = keep(v, Fault::EndEmpty(d.name), out);',
           '    let out = keep(v, Fault::RelationTwice(d.name), out);',
           ('Writfold.Core.Ontology.relation_faults_spec',)),
    Mutant('wf-life-past-selfs-unasked', 'ontology/candidates.rs',
           '    let out = selfs_faults(v, l, &d.past, out);',
           '    let out = selfs_faults(v, l, &d.edges, out);',
           ('Writfold.Core.Ontology.life_faults_spec',)),
    # one subject's facts (#357): an ambiguous end is never chosen (law R)
    Mutant('from-first-of-ambiguous', "instance.rs",
           '            if among(maybe, *at, *len, subject) {\n                Fact::Unknown\n',
           '            if among(maybe, *at, *len, subject) {\n                Fact::Met\n',
           ('Writfold.Core.Instance.from_is_spec',)),
    # one subject's facts: a position outside the snapshot is never a silent miss (law U)
    Mutant('ends-out-of-range-whole', "instance.rs",
           '        } else {\n            return true;\n        }\n',
           '        } else {\n            return false;\n        }\n',
           ('Writfold.Core.Instance.among_loop_spec',)),
    # one subject's facts: a closed link is no end (law V)
    Mutant('ends-count-closed', "instance.rs",
           '            let alive = live(link.closed, told.lifecycle, link.last);\n',
           '            let alive = live(false, told.lifecycle, link.last);\n',
           ('Writfold.Core.Instance.ends_of_loop_spec',)),
    # one subject's facts: an untold lifecycle leaves the ends untold (law U)
    Mutant('ends-untold-is-live', "instance.rs",
           '            let alive = live(link.closed, told.lifecycle, link.last);\n',
           '            let alive = live(link.closed, true, link.last);\n',
           ('Writfold.Core.Instance.ends_of_loop_spec', 'Writfold.Core.Instance.ends_of_spec')),
    # one subject's facts: a live link that may be from the subject leaves the ends untold (law R, U)
    Mutant('ends-ambiguous-whole', "instance.rs",
           '                    Fact::Met | Fact::Unknown => whole = false,\n',
           '                    Fact::Met | Fact::Unknown => {}\n',
           ('Writfold.Core.Instance.ends_of_loop_spec',)),
    # one subject's facts: a live end that did not resolve leaves the ends untold (law U)
    Mutant('ends-unresolved-whole', "instance.rs",
           '                        Endpoint::Ambiguous { .. } | Endpoint::Missing => whole = false,\n',
           '                        Endpoint::Ambiguous { .. } | Endpoint::Missing => {}\n',
           ('Writfold.Core.Instance.ends_of_loop_spec',)),
    # one subject's facts: out:R is read from the one value, never from the links again (law V)
    Mutant('out-own-filter', "instance.rs",
           '    let out = out_atom(&ends);\n',
           '    let out = search(told.whole, !links.is_empty());\n',
           ('Writfold.Core.Instance.interpret_spec',)),
    # one subject's facts: out:R says none only over whole ends (law U)
    Mutant('out-ignores-whole', "instance.rs",
           '    search(ends.whole, !ends.ends.is_empty())\n',
           '    search(true, !ends.ends.is_empty())\n',
           ('Writfold.Core.Instance.out_atom_spec',)),
    # one subject's facts: a missing end is a misfit only over a whole universe (law U)
    Mutant('count-ignores-whole', "instance.rs",
           '    placed(Fact::Met, counted(ask, ends.whole, &ends.ends))\n',
           '    placed(Fact::Met, counted(ask, true, &ends.ends))\n',
           ('Writfold.Core.Instance.count_place_spec',)),
    # gate inputs (#116), law U: a member that did not read leaves the inputs unbound
    Mutant("input-whole-ignores-members", "gate/input.rs",
           "    every(listed) && every(members)\n",
           "    every(listed)\n",
           ("Writfold.Core.GateInput.whole_spec", "Writfold.Core.GateInput.gate_input_unread_never_whole",
            "Writfold.Core.GateInput.gate_input_unlisted_never_whole")),
    # gate inputs: a declared input that was not listed leaves the inputs unbound
    Mutant("input-whole-ignores-listed", "gate/input.rs",
           "    every(listed) && every(members)\n",
           "    every(members)\n",
           ("Writfold.Core.GateInput.whole_spec", "Writfold.Core.GateInput.gate_input_unlisted_never_whole",
            "Writfold.Core.GateInput.gate_input_unread_never_whole")),
    # gate inputs: one unread flag is enough, the last one included
    Mutant("input-every-skips-last", "gate/input.rs",
           "    while index < flags.len() {\n        if !flags[index] {",
           "    while index + 1 < flags.len() {\n        if !flags[index] {",
           ("Writfold.Core.GateInput.every_loop_spec",)),
    # gate inputs: config-only drift while the command ran is not held
    Mutant("input-held-ignores-bytes", "gate/input.rs",
           "        && super::premise::same_set(paths, paths_after)\n        && super::premise::same_set(digests, digests_after)\n",
           "        && super::premise::same_set(paths, paths_after)\n",
           ("Writfold.Core.GateInput.held_spec", "Writfold.Core.GateInput.gate_input_config_drift",
            "Writfold.Core.GateInput.gate_input_membership_drift")),
    # gate inputs: membership-only drift while the command ran is not held
    Mutant("input-held-ignores-membership", "gate/input.rs",
           "    whole_after\n        && super::premise::same_set(paths, paths_after)\n",
           "    whole_after\n",
           ("Writfold.Core.GateInput.held_spec", "Writfold.Core.GateInput.gate_input_membership_drift",
            "Writfold.Core.GateInput.gate_input_config_drift")),
    # gate inputs: inputs that no longer read after the command are not held (law U)
    Mutant("input-held-ignores-unread", "gate/input.rs",
           "    whole_after\n        && super::premise::same_set(paths, paths_after)\n",
           "    super::premise::same_set(paths, paths_after)\n",
           ("Writfold.Core.GateInput.held_spec", "Writfold.Core.GateInput.gate_input_unread_after",
            "Writfold.Core.GateInput.gate_input_membership_drift", "Writfold.Core.GateInput.gate_input_config_drift")),
    # gate inputs: the capture race: inputs that moved while the command ran never pass
    Mutant("input-outcome-ignores-held", "gate/input.rs",
           "    } else {\n        outcome_kept(ending, true, answered, kept)\n    }",
           "    } else {\n        outcome_kept(ending, subject_moved, answered, kept)\n    }",
           ("Writfold.Core.GateInput.outcome_spec", "Writfold.Core.GateInput.gate_input_moved_never_pass")),
    # gate inputs: inputs that held change nothing
    Mutant("input-outcome-held-unknown", "gate/input.rs",
           "    if held {\n        outcome_kept(ending, subject_moved, answered, kept)",
           "    if held {\n        outcome_kept(ending, true, answered, kept)",
           ("Writfold.Core.GateInput.outcome_spec", "Writfold.Core.GateInput.gate_input_held_refines")),
    # #392 a call's account: a member that passes alone is never named as the cause
    Mutant("witness-any-member", "guard/call.rs",
           "        Decision::Deny => matches!(own, Decision::Deny),",
           "        Decision::Deny => !matches!(own, Decision::Ask),",
           ("Writfold.Core.Guard.witness_spec", "Writfold.Core.Guard.carried_never_witness")),
    # a call's account: a passed call names no member
    Mutant("witness-on-pass", "guard/call.rs",
           "        Decision::Pass => false,",
           "        Decision::Pass => matches!(own, Decision::Pass),",
           ("Writfold.Core.Guard.witness_spec", "Writfold.Core.Guard.carried_never_witness")),
    # a call's account: an asked call names the member that asked
    Mutant("witness-never-asks", "guard/call.rs",
           "        Decision::Ask => matches!(own, Decision::Ask),",
           "        Decision::Ask => false,",
           ("Writfold.Core.Guard.witness_spec", "Writfold.Core.Guard.decide_all_has_witness",
            "Writfold.Core.Delivery.outbound_has_witness")),
    # a call's account: carried counts the members that pass alone, not the refused ones
    Mutant("carried-counts-refused", "guard/call.rs",
           "        if matches!(owns[index], Decision::Pass) {",
           "        if !matches!(owns[index], Decision::Pass) {",
           ("Writfold.Core.Guard.carried_loop_spec",)),
    # a call's account: a passed call carries nothing
    Mutant("carried-on-pass", "guard/call.rs",
           "    if matches!(call, Decision::Pass) {\n        return 0;\n    }\n",
           "",
           ("Writfold.Core.Guard.carried_spec",)),
    # read extent (#371): a read whose counts were not reported is never whole
    Mutant("untold-reads-whole", "extent.rs",
           "        None => Coverage::Untold,\n",
           "        None => Coverage::Whole,\n",
           ("Writfold.Core.Extent.coverage_spec", "Writfold.Core.Extent.untold_never_whole")),
    # read extent: a read that left lines out is not whole
    Mutant("part-reads-whole", "extent.rs",
           "            if l.returned == l.total && (l.total == 0 || l.first == 1) {\n",
           "            if l.total == 0 || l.first == 1 {\n",
           ("Writfold.Core.Extent.coverage_spec", "Writfold.Core.Extent.whole_iff_all_lines")),
    # read extent: a read from another line than the first is not whole
    Mutant("offset-reads-whole", "extent.rs",
           "            if l.returned == l.total && (l.total == 0 || l.first == 1) {\n",
           "            if l.returned == l.total {\n",
           ("Writfold.Core.Extent.coverage_spec", "Writfold.Core.Extent.whole_iff_all_lines")),
    # read extent: a requirement for the whole file needs a whole coverage
    Mutant("whole-ask-ignored", "extent.rs",
           "        return matches!(cover, Coverage::Whole);\n",
           "        return true;\n",
           ("Writfold.Core.Extent.read_witness_spec", "Writfold.Core.Extent.whole_asked_needs_whole")),
    # read extent: a file that could not be read, then or now, is never current
    Mutant("unread-is-current", "extent.rs",
           "    if recorded.is_empty() || present.is_empty() {\n        return false;\n    }\n",
           "",
           ("Writfold.Core.Extent.read_witness_spec", "Writfold.Core.Extent.read_unread_never_current",
            "Writfold.Core.Extent.read_witness_plain_unchanged",
            "Writfold.Core.Extent.whole_asked_needs_whole")),
    # read extent: a read past the line after the reach leaves a gap
    Mutant("chain-skips-gap", "extent.rs",
           "    if before > reach {\n        return reach;\n    }\n",
           "",
           ("Writfold.Core.Extent.extend_spec",)),
    # read extent: reads that disagree on the file's length are no account of it
    Mutant("chain-ignores-total", "extent.rs",
           "    if read.total != total {\n        return false;\n    }\n",
           "",
           ("Writfold.Core.Extent.fits_spec",)),
    # read extent: a chain reaches the last line, not the one before it
    Mutant("chain-one-line-short", "extent.rs",
           "    if reach >= total {\n",
           "    if reach.saturating_add(1) >= total {\n",
           ("Writfold.Core.Extent.chain_loop_spec",)),
    # read extent: no read is no account, never a whole one
    Mutant("chain-none-whole", "extent.rs",
           "    if reads.is_empty() {\n        return Coverage::Untold;\n",
           "    if reads.is_empty() {\n        return Coverage::Whole;\n",
           ("Writfold.Core.Extent.chain_spec",)),
    # a cut line (#387): the last command of a cut line is no witness
    Mutant("cut-last-told", "extent.rs",
           "        hits.len().saturating_sub(1)\n",
           "        hits.len()\n",
           ("Writfold.Core.Extent.told_spec",)),
    # units per member (#375): the first member is owed a unit too
    Mutant("each-skips-first", "listing.rs",
           "    let mut i = 0;\n    while i < n {\n",
           "    let mut i = 1;\n    while i < n {\n",
           ("Writfold.Core.Each.each_spec",)),
    # units per member: no member is listed twice
    Mutant("each-twice", "listing.rs",
           "        out.push(i);\n",
           "        out.push(i);\n        out.push(i);\n",
           ("Writfold.Core.Each.each_loop_spec",)),
    # units per member: over the cap the answer is None, never a list
    Mutant("each-ignores-cap", "listing.rs",
           "    if n > MAX_MEMBERS {\n        return None;\n    }\n",
           "",
           ("Writfold.Core.Each.each_spec",)),
    # a rule's scope (#397): a prefix compared from its first byte
    Mutant("begins-skips-first", "rulescope.rs",
           "    let mut i = 0;\n    while i < upto {\n",
           "    let mut i = 1;\n    while i < upto {\n",
           ("Writfold.Core.RuleScope.begins_spec",)),
    # a rule's scope: `--force=now` is `--force`; `--forcex` is another word
    Mutant("word-names-ignores-value", "rulescope.rs",
           "    word[listed.len()] == b'='\n",
           "    word.len() > listed.len()\n",
           ("Writfold.Core.RuleScope.word_names_spec",)),
    # a rule's scope: every listed word is tried
    Mutant("listed-names-skips-last", "rulescope.rs",
           "    while i < listed.len() {\n",
           "    while i + 1 < listed.len() {\n",
           ("Writfold.Core.RuleScope.listed_names_loop_spec",)),
    # a rule's scope: every word of the command is looked at, not its first
    Mutant("among-first-word-only", "rulescope.rs",
           "        if listed_names(listed, &words[i]) {\n            return true;\n        }\n        i += 1;\n",
           "        if listed_names(listed, &words[i]) {\n            return true;\n        }\n        i = words.len();\n",
           ("Writfold.Core.RuleScope.any_listed_loop_spec",)),
    # a rule's scope: a word that did not read is a doubt, never an absence
    Mutant("word-fact-unread-unmet", "rulescope.rs",
           "    search(all_read, any_listed(listed, words))\n",
           "    search(true, any_listed(listed, words))\n",
           ("Writfold.Core.RuleScope.word_fact_spec", "Writfold.Core.RuleScope.word_fact_unread_never_unmet")),
    # a rule's scope: an absent `command_has` takes every command
    Mutant("scope-absent-has-excludes", "rulescope.rs",
           "    let included = if has.is_empty() {\n        Fact::Met\n",
           "    let included = if has.is_empty() {\n        Fact::Unmet\n",
           ("Writfold.Core.RuleScope.in_word_scope_spec",)),
    # a rule's scope: a `command_lacks` word that is there leaves the rule out
    Mutant("scope-ignores-lacks", "rulescope.rs",
           "        word_fact(lacks, words, all_read)\n",
           "        Fact::Unmet\n",
           ("Writfold.Core.RuleScope.in_word_scope_spec",)),
    # tool-name patterns: `mcp__forge__*` takes its family only
    Mutant("takes-everything", "rulescope.rs",
           "        begins(pattern, n - 1, tool)\n",
           "        true\n",
           ("Writfold.Core.RuleScope.pattern_takes_spec",)),
    Mutant("takes-ignores-prefix", "rulescope.rs",
           "        begins(pattern, n - 1, tool)\n",
           "        n - 1 <= tool.len()\n",
           ("Writfold.Core.RuleScope.pattern_takes_spec",)),
    # tool-name patterns: a name without `*` decides as `==` did
    Mutant("takes-star-changes-exact", "rulescope.rs",
           "        n == tool.len() && begins(pattern, n, tool)\n",
           "        begins(pattern, n, tool)\n",
           ("Writfold.Core.RuleScope.pattern_takes_spec",)),
    # law P at the receiver (#376): approved and own hold, a candidate's refuses, a given one is untold
    Mutant("given-met", "receiver.rs",
           "        Origin::Given => Fact::Unknown,\n",
           "        Origin::Given => Fact::Met,\n",
           ("Writfold.Core.Receiver.origin_fact_spec",)),
    Mutant("candidate-unknown", "receiver.rs",
           "        Origin::Candidate => Fact::Unmet,\n",
           "        Origin::Candidate => Fact::Unknown,\n",
           ("Writfold.Core.Receiver.origin_fact_spec",)),
    # the receiver: two facts together, a refusal before a doubt
    Mutant("doubt-before-refusal", "receiver.rs",
           "    if matches!(a, Fact::Unmet) || matches!(b, Fact::Unmet) {\n        Fact::Unmet\n    } else if matches!(a, Fact::Unknown) || matches!(b, Fact::Unknown) {\n        Fact::Unknown\n",
           "    if matches!(a, Fact::Unknown) || matches!(b, Fact::Unknown) {\n        Fact::Unknown\n    } else if matches!(a, Fact::Unmet) || matches!(b, Fact::Unmet) {\n        Fact::Unmet\n",
           ("Writfold.Core.Receiver.both_facts_spec",)),
    # the receiver: the gates' verdict is a conjunct, and every input counts
    Mutant("skip-verdict", "receiver.rs",
           "    both_facts(both_facts(policy, judged), verdict)\n",
           "    both_facts(both_facts(policy, judged), Fact::Met)\n",
           ("Writfold.Core.Receiver.received_spec",)),
    Mutant("skip-procedure", "receiver.rs",
           "        origin_fact(origins.procedure),\n",
           "        origin_fact(origins.evidence),\n",
           ("Writfold.Core.Receiver.received_spec",)),
    Mutant("skip-evidence", "receiver.rs",
           "        origin_fact(origins.evidence),\n",
           "        origin_fact(origins.procedure),\n",
           ("Writfold.Core.Receiver.received_spec",)),
    # the plan's standing at a guard (#377): a stale done step is a witness
    Mutant("stale-step-fresh", "planfresh.rs",
           "            if stale > 0 {\n                Fact::Unmet\n",
           "            if stale > 0 {\n                Fact::Met\n",
           ("Writfold.Core.PlanFresh.plan_fact_spec", "Writfold.Core.PlanFresh.stale_step_never_fresh",
            "Writfold.Core.PlanFresh.fresh_iff")),
    Mutant("stale-is-unknown", "planfresh.rs",
           "            if stale > 0 {\n                Fact::Unmet\n",
           "            if stale > 0 {\n                Fact::Unknown\n",
           ("Writfold.Core.PlanFresh.plan_fact_spec",)),
    # plan.fresh: a done step whose records did not read never passes
    Mutant("unread-step-fresh", "planfresh.rs",
           "            } else if unread > 0 {\n                Fact::Unknown\n",
           "            } else if unread > 0 {\n                Fact::Met\n",
           ("Writfold.Core.PlanFresh.plan_fact_spec", "Writfold.Core.PlanFresh.unread_plan_never_fresh",
            "Writfold.Core.PlanFresh.fresh_iff")),
    # plan.fresh: neither a failed read nor the absence of a run passes
    Mutant("unread-plan-fresh", "planfresh.rs",
           "        Looked::No | Looked::Failed => Fact::Unknown,\n",
           "        Looked::No => Fact::Unknown,\n        Looked::Failed => Fact::Met,\n",
           ("Writfold.Core.PlanFresh.plan_fact_spec", "Writfold.Core.PlanFresh.stale_step_never_fresh",
            "Writfold.Core.PlanFresh.unread_plan_never_fresh", "Writfold.Core.PlanFresh.fresh_iff")),
    Mutant("unlooked-plan-fresh", "planfresh.rs",
           "        Looked::No | Looked::Failed => Fact::Unknown,\n",
           "        Looked::No => Fact::Met,\n        Looked::Failed => Fact::Unknown,\n",
           ("Writfold.Core.PlanFresh.plan_fact_spec", "Writfold.Core.PlanFresh.stale_step_never_fresh",
            "Writfold.Core.PlanFresh.unread_plan_never_fresh", "Writfold.Core.PlanFresh.fresh_iff")),
    # plan.fresh: a doubt never hides a witness
    Mutant("doubt-hides-stale", "planfresh.rs",
           "            if stale > 0 {\n                Fact::Unmet\n            } else if unread > 0 {\n                Fact::Unknown\n",
           "            if unread > 0 {\n                Fact::Unknown\n            } else if stale > 0 {\n                Fact::Unmet\n",
           ("Writfold.Core.PlanFresh.plan_fact_spec", "Writfold.Core.PlanFresh.stale_step_never_fresh",
            "Writfold.Core.PlanFresh.fresh_iff")),
    # #111: adjacent recorded loop exits
    Mutant("delta-empty-same", "exits.rs",
           "if prior.is_empty() || current.is_empty()",
           "if prior.is_empty() && !current.is_empty()",
           ("Writfold.Core.Exits.delta_spec",)),
    Mutant("delta-inverted", "exits.rs",
           "else if crate::bytes::same(prior, current)",
           "else if !crate::bytes::same(prior, current)",
           ("Writfold.Core.Exits.delta_spec",)),
    Mutant("delta-new-checker", "exits.rs",
           "(Delta::Same, Outcome::Pass, Outcome::Pass)",
           "(_, Outcome::Pass, Outcome::Pass)",
           ("Writfold.Core.Exits.outcome_delta_spec",)),
    Mutant("delta-doubts-same", "exits.rs",
           "_ => Delta::Unknown,",
           "(Delta::Same, Outcome::Unknown, Outcome::Unknown) => Delta::Same,\n        _ => Delta::Unknown,",
           ("Writfold.Core.Exits.outcome_delta_spec",)),
    Mutant("delta-flaky-same", "exits.rs",
           "(Delta::Same, Outcome::Fail, Outcome::Pass) => Delta::Changed,",
           "(Delta::Same, Outcome::Fail, Outcome::Pass) => Delta::Same,",
           ("Writfold.Core.Exits.outcome_delta_spec",)),
    Mutant("compare-first-body", "exits.rs",
           "c.round <= 2",
           "c.round <= 1",
           ("Writfold.Core.Exits.compare_spec",)),
    Mutant("compare-gap", "exits.rs",
           "p.round != c.round - 1",
           "p.round > c.round - 1",
           ("Writfold.Core.Exits.compare_spec",)),
    Mutant("compare-other-context", "exits.rs",
           "delta(&p.context, &c.context)",
           "delta(&p.context, &p.context)",
           ("Writfold.Core.Exits.compare_spec",)),
    # Keep the early return: joining this arm into `reused` instead fails
    # extraction. Even an all-unknown report must not invent a bound pair.
    Mutant("compare-absent-reference", "exits.rs",
           "Delta::Unknown => return None,",
           "Delta::Unknown => return Some(Comparison { reused: false, "
           "subject: Delta::Unknown, inputs: Delta::Unknown, "
           "definition: Delta::Unknown, outcome: Delta::Unknown }),",
           ("Writfold.Core.Exits.compare_spec",)),
    Mutant("compare-reuse-as-rerun", "exits.rs",
           "Delta::Same => true,",
           "Delta::Same => false,",
           ("Writfold.Core.Exits.compare_spec",)),
    Mutant("compare-subject-from-receipt", "exits.rs",
           "delta(&p.subject, &c.subject)",
           "delta(&p.receipt, &c.receipt)",
           ("Writfold.Core.Exits.compare_spec",)),
    Mutant("compare-inputs-from-subject", "exits.rs",
           "delta(&p.inputs, &c.inputs)",
           "delta(&p.subject, &c.subject)",
           ("Writfold.Core.Exits.compare_spec",)),
    Mutant("compare-definition-from-inputs", "exits.rs",
           "delta(&p.definition, &c.definition)",
           "delta(&p.inputs, &c.inputs)",
           ("Writfold.Core.Exits.compare_spec",)),
    Mutant("compare-prior-twice", "exits.rs",
           "outcome_delta(definition, p.outcome, c.outcome)",
           "outcome_delta(definition, p.outcome, p.outcome)",
           ("Writfold.Core.Exits.compare_spec",)),
    # #110: no stale or incomplete revision, no arbitrary fork choice
    Mutant("reroute-moved", "reroute.rs",
           "parent), Pin::Held", "parent), Pin::Held | Pin::Moved",
           ("Writfold.Core.Reroute.admit_spec",)),
    Mutant("reroute-closed", "reroute.rs", "b.open &&", "true &&",
           ("Writfold.Core.Reroute.admit_spec",)),
    Mutant("reroute-disorder", "reroute.rs", "b.clean &&", "true &&",
           ("Writfold.Core.Reroute.admit_spec",)),
    Mutant("reroute-nested", "reroute.rs", "b.flat &&", "true &&",
           ("Writfold.Core.Reroute.admit_spec",)),
    Mutant("reroute-unpinned", "reroute.rs", "b.pinned &&", "true &&",
           ("Writfold.Core.Reroute.admit_spec",)),
    Mutant("reroute-policy", "reroute.rs", "b.policy_same &&", "true &&",
           ("Writfold.Core.Reroute.admit_spec",)),
    Mutant("reroute-drop", "reroute.rs", "b.permutation &&", "true &&",
           ("Writfold.Core.Reroute.admit_spec",)),
    Mutant("reroute-noop", "reroute.rs", "&& b.changed", "&& true",
           ("Writfold.Core.Reroute.admit_spec",)),
    Mutant("reroute-before", "reroute.rs", "previous <= begin &&", "true &&",
           ("Writfold.Core.Reroute.segment_spec",)),
    Mutant("reroute-backwards", "reroute.rs", "begin <= end &&", "true &&",
           ("Writfold.Core.Reroute.segment_spec",)),
    Mutant("reroute-double", "reroute.rs", "&& fresh\n", "&& true\n",
           ("Writfold.Core.Reroute.segment_spec",)),
    Mutant("reroute-first", "reroute.rs", "!first || root", "first || root",
           ("Writfold.Core.Reroute.inherit_spec",)),
    Mutant("reroute-root", "reroute.rs", "|| root ||", "|| false ||",
           ("Writfold.Core.Reroute.inherit_spec",)),
    Mutant("reroute-return", "reroute.rs", "|| returning", "|| false",
           ("Writfold.Core.Reroute.inherit_spec",)),
    Mutant("reroute-pending", "reroute.rs", "!pending ||", "pending ||",
           ("Writfold.Core.Reroute.settled_spec",)),
    Mutant("reroute-unreachable", "reroute.rs", "(reachable &&", "(true &&",
           ("Writfold.Core.Reroute.settled_spec",)),
    Mutant("reroute-bury", "reroute.rs", "&& !closing)", "&& true)",
           ("Writfold.Core.Reroute.settled_spec",)),
    Mutant("reroute-orphan", "reroute.rs", "if remaining == 0 {", "if remaining <= 1 {",
           ("Writfold.Core.Reroute.next_spec",)),
    Mutant("reroute-stranded", "reroute.rs", "children == 0 && all_current", "children == 0 || all_current",
           ("Writfold.Core.Reroute.next_spec",)),
    Mutant("reroute-fork", "reroute.rs", "else if children == 1", "else if children >= 1",
           ("Writfold.Core.Reroute.next_spec",)),
    # #429, #111: every sibling counts, but only bodies give ranks
    Mutant("slot-compact-gap", "exit_history.rs",
           "ordinal != position", "ordinal < position",
           ("Writfold.Core.ExitHistory.slot_spec",)),
    Mutant("slot-ordinal-as-rank", "exit_history.rs",
           "rank == wanted", "ordinal == wanted",
           ("Writfold.Core.ExitHistory.slot_spec",)),
    Mutant("slot-other-body", "exit_history.rs",
           "body && rank", "!body && rank",
           ("Writfold.Core.ExitHistory.slot_spec",)),
    Mutant("history-conflicting-close", "exit_history.rs",
           "h.conflicting_closes == 0", "h.conflicting_closes <= 1",
           ("Writfold.Core.ExitHistory.history_spec",)),
    Mutant("history-lost-slot", "exit_history.rs",
           "h.bad_slots == 0", "h.bad_slots <= 1",
           ("Writfold.Core.ExitHistory.history_spec",)),
    Mutant("history-over-bound", "exit_history.rs",
           "h.bodies <= h.maximum", "h.bodies >= h.maximum",
           ("Writfold.Core.ExitHistory.history_spec",)),
    Mutant("history-not-again", "exit_history.rs",
           "&& h.again", "&& !h.again",
           ("Writfold.Core.ExitHistory.history_spec",)),
    Mutant("history-duplicate-gate", "exit_history.rs",
           "h.gates == 1", "h.gates >= 1",
           ("Writfold.Core.ExitHistory.history_spec",)),
    Mutant("exit-missing-whole", "exit_history.rs",
           "pair else { return true }", "pair else { return false }",
           ("Writfold.Core.ExitHistory.partial_spec",)),
    Mutant("exit-unknown-whole", "exit_history.rs",
           "matches!(c.inputs, Delta::Unknown)", "matches!(c.inputs, Delta::Same)",
           ("Writfold.Core.ExitHistory.partial_spec",)),
    # #429: prospective mechanical exit capture
    Mutant("exit-key-stores", "exit_capture.rs",
           "command.stores != 0",
           "command.stores > 1",
           ("Writfold.Core.ExitCapture.repository_key_spec",)),
    Mutant("exit-key-name-alone", "exit_capture.rs",
           "!c.named || !remote || matches!(found, Some(_))",
           "!c.named || matches!(found, Some(_))",
           ("Writfold.Core.ExitCapture.repository_key_spec",)),
    Mutant("exit-key-ignore-mirror", "exit_capture.rs",
           "c.primary || c.mirror",
           "c.primary",
           ("Writfold.Core.ExitCapture.repository_key_spec",)),
    Mutant("exit-key-ignore-competitor", "exit_capture.rs",
           "if c.named || remote {",
           "if c.named && remote {",
           ("Writfold.Core.ExitCapture.repository_key_spec",)),
    Mutant("exit-key-take-last", "exit_capture.rs",
           "!remote || matches!(found, Some(_))",
           "!remote",
           ("Writfold.Core.ExitCapture.repository_key_spec",)),
    Mutant("exit-capture-other-key", "exit_capture.rs",
           "key != recorded || f.scope != command.scope",
           "f.scope != command.scope",
           ("Writfold.Core.ExitCapture.capture_exit_spec",)),
    Mutant("exit-capture-other-scope", "exit_capture.rs",
           "key != recorded || f.scope != command.scope",
           "key != recorded",
           ("Writfold.Core.ExitCapture.capture_exit_spec",)),
    Mutant("exit-capture-any-class", "exit_capture.rs",
           "!f.mechanical || !matches!(f.subject",
           "!matches!(f.subject",
           ("Writfold.Core.ExitCapture.capture_exit_spec",)),
    Mutant("exit-capture-record", "exit_capture.rs",
           "matches!(f.subject, Subject::Repository)",
           "matches!(f.subject, Subject::Repository | Subject::Record)",
           ("Writfold.Core.ExitCapture.capture_exit_spec",)),
    Mutant("exit-capture-stale", "exit_capture.rs",
           "!current(&f.evidence)",
           "!f.evidence.bound",
           ("Writfold.Core.ExitCapture.capture_exit_spec",)),
    Mutant("exit-capture-waived", "exit_capture.rs",
           "(Standing::Checked(State::Failed), Outcome::Fail)",
           "(Standing::Checked(State::Failed) | Standing::Waived, Outcome::Fail)",
           ("Writfold.Core.ExitCapture.capture_exit_spec",)),
    Mutant("exit-capture-failure-as-unknown", "exit_capture.rs",
           "(Standing::Checked(State::Unknown), Outcome::Unknown)",
           "(Standing::Checked(State::Unknown), Outcome::Fail)",
           ("Writfold.Core.ExitCapture.capture_exit_spec",)),
    Mutant("exit-capture-pin-from-path", "exit_capture.rs",
           "pin: f.pin,",
           "pin: f.path,",
           ("Writfold.Core.ExitCapture.capture_exit_spec",)),
    # #429: exact premise binding at a recorded exit
    Mutant("exit-lookup-other-key", "exit_inputs.rs",
           "if rows[i].0 == record", "if rows[i].0 != record",
           ("Writfold.Core.ExitInputs.blob_for_spec",)),
    Mutant("exit-lookup-key-as-blob", "exit_inputs.rs",
           "return Some(rows[i].1);", "return Some(rows[i].0);",
           ("Writfold.Core.ExitInputs.blob_for_spec",)),
    Mutant("exit-join-extra-row", "exit_inputs.rs",
           "declared.len() != recorded.len()", "declared.len() > recorded.len()",
           ("Writfold.Core.ExitInputs.exit_inputs_spec",)),
    Mutant("exit-join-duplicate-key", "exit_inputs.rs",
           "matches!(blob_for(record, &pairs), Some(_))",
           "matches!(blob_for(record, &pairs), Some(0))",
           ("Writfold.Core.ExitInputs.exit_inputs_loop_spec",)),
    Mutant("exit-join-malformed-key", "exit_inputs.rs",
           "if record == 0 ||", "if record == 1 ||",
           ("Writfold.Core.ExitInputs.exit_inputs_loop_spec",)),
    Mutant("exit-join-missing-row", "exit_inputs.rs",
           "blob_for(record, recorded) else {\n            return Inputs::Invalid;",
           "blob_for(record, recorded) else {\n            return Inputs::Unknown;",
           ("Writfold.Core.ExitInputs.exit_inputs_loop_spec",)),
    Mutant("exit-join-malformed-blob", "exit_inputs.rs",
           "if blob == 0", "if blob == 1",
           ("Writfold.Core.ExitInputs.exit_inputs_loop_spec",)),
    Mutant("exit-join-receipt-order", "exit_inputs.rs",
           "pairs.push((record, blob));", "pairs.push(recorded[i]);",
           ("Writfold.Core.ExitInputs.exit_inputs_loop_spec",)),
    Mutant("exit-join-positional-blob", "exit_inputs.rs",
           "pairs.push((record, blob));", "pairs.push((record, recorded[i].1));",
           ("Writfold.Core.ExitInputs.exit_inputs_loop_spec",)),
    Mutant("exit-join-absent-empty", "exit_inputs.rs",
           "if order_known {", "if order_known || pairs.is_empty() {",
           ("Writfold.Core.ExitInputs.exit_inputs_loop_spec",)),
    # #429: a requested exit and its own pinned receipt
    Mutant("bind-exit-duplicate-event", "exit_binding.rs",
           "event.event_count == 1",
           "event.event_count >= 1",
           ("Writfold.Core.ExitBinding.bind_exit_spec",)),
    Mutant("bind-exit-duplicate-item", "exit_binding.rs",
           "event.until_count == 1",
           "event.until_count >= 1",
           ("Writfold.Core.ExitBinding.bind_exit_spec",)),
    Mutant("bind-exit-duplicate-filing", "exit_binding.rs",
           "receipt.candidate_count == 1",
           "receipt.candidate_count >= 1",
           ("Writfold.Core.ExitBinding.bind_exit_spec",)),
    Mutant("bind-exit-other-parent", "exit_binding.rs",
           "at.parent == want.parent",
           "at.parent != 0",
           ("Writfold.Core.ExitBinding.bind_exit_spec",)),
    Mutant("bind-exit-other-round", "exit_binding.rs",
           "at.round == want.round",
           "at.round >= 2",
           ("Writfold.Core.ExitBinding.bind_exit_spec",)),
    Mutant("bind-exit-other-closure", "exit_binding.rs",
           "at.closure == want.closure",
           "at.closure != 0",
           ("Writfold.Core.ExitBinding.bind_exit_spec",)),
    Mutant("bind-exit-other-run", "exit_binding.rs",
           "receipt.run == want.run",
           "receipt.run != 0",
           ("Writfold.Core.ExitBinding.bind_exit_spec",)),
    Mutant("bind-exit-other-gate", "exit_binding.rs",
           "receipt.gate == want.gate",
           "receipt.gate != 0",
           ("Writfold.Core.ExitBinding.bind_exit_spec",)),
    Mutant("bind-exit-lost-evidence", "exit_binding.rs",
           "receipt.intact && receipt.retained_intact",
           "receipt.intact",
           ("Writfold.Core.ExitBinding.bind_exit_spec",)),
    Mutant("bind-exit-record-subject", "exit_binding.rs",
           "&& !receipt.record_subject",
           "&& receipt.record_subject",
           ("Writfold.Core.ExitBinding.bind_exit_spec",)),
    Mutant("bind-exit-stale", "exit_binding.rs",
           "(Standing::Checked(State::Failed), Outcome::Fail)",
           "(Standing::Checked(State::Stale), Outcome::Fail)",
           ("Writfold.Core.ExitBinding.bind_exit_spec",)),
    Mutant("bind-exit-other-repository", "exit_binding.rs",
           "event.repository == receipt.repository",
           "receipt.repository != 0",
           ("Writfold.Core.ExitBinding.bind_exit_spec",)),
    Mutant("bind-exit-other-scope", "exit_binding.rs",
           "event.scope == receipt.scope",
           "receipt.scope != 0",
           ("Writfold.Core.ExitBinding.bind_exit_spec",)),
    Mutant("bind-exit-other-definition", "exit_binding.rs",
           "delta(&event.definition, &receipt.definition)",
           "delta(&event.definition, &event.definition)",
           ("Writfold.Core.ExitBinding.bind_exit_spec",)),
    Mutant("bind-exit-other-pin", "exit_binding.rs",
           "pin.digest == receipt.pin.digest",
           "receipt.pin.digest != 0",
           ("Writfold.Core.ExitBinding.bind_exit_spec",)),
    Mutant("bind-exit-other-reference", "exit_binding.rs",
           "delta(&pin.reference, &receipt.pin.reference)",
           "delta(&pin.reference, &pin.reference)",
           ("Writfold.Core.ExitBinding.bind_exit_spec",)),
    Mutant("bind-exit-conflict", "exit_binding.rs",
           "pin.digest != other.digest",
           "pin.digest == other.digest",
           ("Writfold.Core.ExitBinding.bind_exit_spec",)),
    Mutant("bind-exit-inputs-from-checker", "exit_binding.rs",
           "        inputs,\n",
           "        inputs: event.definition,\n",
           ("Writfold.Core.ExitBinding.bind_exit_spec",)),
    # #422: independent readings of the acceptance pin and current citations
    Mutant("drift-different-held", "readings.rs",
           "Pin::Moved => Fact::Unmet",
           "Pin::Moved => Fact::Met",
           ("Writfold.Core.Drift.binding_spec",)),
    Mutant("drift-earlier-compares", "readings.rs",
           "(Workflow::V3, Some(old), Some(now))",
           "(Workflow::Earlier | Workflow::V3, Some(old), Some(now))",
           ("Writfold.Core.Drift.binding_spec",)),
    Mutant("drift-absent-held", "readings.rs",
           "_ => Fact::Unknown,",
           "(Workflow::V3, None, _) => Fact::Met,\n        _ => Fact::Unknown,",
           ("Writfold.Core.Drift.binding_spec",)),
    Mutant("drift-unread-moved", "readings.rs",
           "_ => Fact::Unknown,",
           "(Workflow::V3, Some(_), None) => Fact::Unmet,\n        _ => Fact::Unknown,",
           ("Writfold.Core.Drift.binding_spec",)),
    Mutant("drift-invalid-legacy", "readings.rs",
           "(Workflow::Earlier, None)",
           "(Workflow::Earlier, None) | (Workflow::V3, _)",
           ("Writfold.Core.Drift.binding_spec",)),
    Mutant("drift-legacy-fault", "readings.rs",
           "!legacy && matches!(matches, Fact::Unknown)",
           "matches!(matches, Fact::Unknown)",
           ("Writfold.Core.Drift.binding_spec",)),
    Mutant("drift-unchecked-fresh", "readings.rs",
           "None => unchecked += 1",
           "None => fresh += 1",
           ("Writfold.Core.Drift.evidence_spec",)),
    Mutant("drift-due-stale", "readings.rs",
           "Some(v) => match current(v)",
           "Some(Verdict::Due) => stale += 1,\n            Some(v) => match current(v)",
           ("Writfold.Core.Drift.evidence_spec",)),
    Mutant("drift-cut-empty", "readings.rs",
           "!cut && seen.is_empty()",
           "seen.is_empty()",
           ("Writfold.Core.Drift.evidence_spec",)),
    Mutant("drift-cut-whole", "readings.rs",
           "unchecked > 0 || cut",
           "unchecked > 0 || false",
           ("Writfold.Core.Drift.evidence_spec",)),
    Mutant("drift-empty-current", "readings.rs",
           "!partial && fresh > 0",
           "!partial",
           ("Writfold.Core.Drift.evidence_spec",)),
    Mutant("drift-cut-current", "readings.rs",
           "!partial && fresh > 0",
           "unknown == 0 && unchecked == 0 && fresh > 0",
           ("Writfold.Core.Drift.evidence_spec",)),
    Mutant("drift-gap-hides-stale", "readings.rs",
           "if stale > 0 {",
           "if unchecked > 0 {\n        Fact::Unknown\n    } else if stale > 0 {",
           ("Writfold.Core.Drift.evidence_spec",)),
    Mutant("drift-drop-tail", "readings.rs",
           "while i < seen.len()",
           "while i < seen.len() && i < details",
           ("Writfold.Core.Drift.evidence_spec",)),
    Mutant("drift-omitted-zero", "readings.rs",
           "seen.len().saturating_sub(details)",
           "0",
           ("Writfold.Core.Drift.evidence_spec",)),
    # #139: declared decision disputes and warning coverage
    Mutant("dispute-draft-live", "conflict.rs",
           "State::Accepted | State::Applied",
           "State::Draft | State::Accepted | State::Applied",
           ("Writfold.Core.Conflict.live_spec",)),
    Mutant("dispute-landing-dead", "conflict.rs",
           " | State::Landing => Fact::Met,",
           " => Fact::Met,\n        State::Landing => Fact::Unmet,",
           ("Writfold.Core.Conflict.live_spec",)),
    Mutant("dispute-missing-dead", "conflict.rs",
           "State::Other => Fact::Unknown",
           "State::Other => Fact::Unmet",
           ("Writfold.Core.Conflict.live_spec",)),
    Mutant("dispute-missing-subject", "conflict.rs",
           "(Some(true), Some(true), true)",
           "(_, Some(true), true)",
           ("Writfold.Core.Conflict.scope_spec",)),
    Mutant("dispute-mixed-qualifiers", "conflict.rs",
           "(Some(true), Some(true), true)",
           "(Some(true), _, true)",
           ("Writfold.Core.Conflict.scope_spec",)),
    Mutant("dispute-other-version", "conflict.rs",
           "(Some(true), Some(true), true)",
           "(Some(true), Some(_), true)",
           ("Writfold.Core.Conflict.scope_spec",)),
    Mutant("dispute-ignore-condition", "conflict.rs",
           "(Some(true), Some(true), true)",
           "(Some(true), Some(true), _)",
           ("Writfold.Core.Conflict.scope_spec",)),
    Mutant("dispute-unsourced", "conflict.rs",
           "if !sourced {",
           "if !sourced && matches!(origin, DisputeOrigin::Unknown) {",
           ("Writfold.Core.Conflict.resolve_spec",)),
    Mutant("dispute-inferred-authored", "conflict.rs",
           "                    Finding::Inferred\n",
           "                    Finding::Declared\n",
           ("Writfold.Core.Conflict.resolve_spec",)),
    Mutant("dispute-unknown-authored", "conflict.rs",
           "DisputeOrigin::Unknown => Finding::Unknown",
           "DisputeOrigin::Unknown => Finding::Declared",
           ("Writfold.Core.Conflict.resolve_spec",)),
    Mutant("dispute-retired-live", "conflict.rs",
           "DisputeOrigin::Retired => Finding::Out",
           "DisputeOrigin::Retired => Finding::Declared",
           ("Writfold.Core.Conflict.resolve_spec",)),
    Mutant("dispute-missing-end", "conflict.rs",
           " | (_, Fact::Unknown, _) |",
           " |",
           ("Writfold.Core.Conflict.resolve_spec",)),
    Mutant("dispute-wrong-scope", "conflict.rs",
           "(Fact::Met, Fact::Met, Fact::Met)",
           "(Fact::Met, Fact::Met, _)",
           ("Writfold.Core.Conflict.resolve_spec",)),
    Mutant("dispute-forget-witness", "conflict.rs",
           "Finding::Unknown => gap = true,",
           "Finding::Unknown => { gap = true; witness = false; }",
           ("Writfold.Core.Conflict.report_spec",)),
    Mutant("dispute-inference-counts", "conflict.rs",
           "Finding::Inferred | Finding::Out => {}",
           "Finding::Inferred => witness = true, Finding::Out => {}",
           ("Writfold.Core.Conflict.report_spec",)),
    Mutant("dispute-skip-gap", "conflict.rs",
           "Finding::Unknown => gap = true,",
           "Finding::Unknown => gap = false,",
           ("Writfold.Core.Conflict.report_spec",)),
    Mutant("dispute-cut-whole", "conflict.rs",
           "let mut gap = cut;",
           "let mut gap = false;",
           ("Writfold.Core.Conflict.report_spec",)),
    Mutant("dispute-omit-warning", "conflict.rs",
           "hidden = true;",
           "hidden = false;",
           ("Writfold.Core.Conflict.report_spec",)),
    # #419: the admission of extra asset keys, before value checking
    Mutant("fields-empty-needs-kind", "ontology/asset_fields.rs",
           "if supplied.is_empty() {",
           "if supplied.is_empty() { if !listed { return Some(Problem::Unresolved); }",
           ("Writfold.Core.AssetFields.field_problem_spec",)),
    Mutant("fields-unlisted", "ontology/asset_fields.rs",
           "!listed || matches != 1", "matches != 1",
           ("Writfold.Core.AssetFields.field_problem_spec",)),
    Mutant("fields-no-match", "ontology/asset_fields.rs",
           "matches != 1", "matches > 1",
           ("Writfold.Core.AssetFields.field_problem_spec",)),
    Mutant("fields-two-matches", "ontology/asset_fields.rs",
           "matches != 1", "matches == 0 || matches > 2",
           ("Writfold.Core.AssetFields.field_problem_spec",)),
    Mutant("fields-child-enough", "ontology/asset_fields.rs",
           "matches != 1 || !rooted", "matches != 1",
           ("Writfold.Core.AssetFields.field_problem_spec",)),
    Mutant("fields-unchecked-clean", "ontology/asset_fields.rs",
           "match errors {\n        None => return Some(Problem::Unchecked),\n        Some(0) => (),\n"
           "        Some(_) => return Some(Problem::Invalid),\n    }",
           "if errors.unwrap_or(0) > 0 { return Some(Problem::Invalid); }",
           ("Writfold.Core.AssetFields.field_problem_spec",)),
    Mutant("fields-ignore-errors", "ontology/asset_fields.rs",
           "Some(_) => return Some(Problem::Invalid),", "Some(_) => (),",
           ("Writfold.Core.AssetFields.field_problem_spec",)),
    Mutant("fields-adjacent-only", "ontology/asset_fields.rs",
           "count_id(supplied, key) > 1", "i + 1 < supplied.len() && supplied[i + 1] == key",
           ("Writfold.Core.AssetFields.field_problem_loop_spec",)),
    Mutant("fields-declared-protected", "ontology/asset_fields.rs",
           "count_id(protected, key) > 0",
           "count_id(protected, key) > 0 && count_id(declared, key) == 0",
           ("Writfold.Core.AssetFields.field_problem_loop_spec",)),
    Mutant("fields-typo", "ontology/asset_fields.rs",
           "count_id(declared, key) == 0", "!declared.is_empty() && count_id(declared, key) == 0",
           ("Writfold.Core.AssetFields.field_problem_loop_spec",)),
    Mutant("fields-single-declaration", "ontology/asset_fields.rs",
           "count_id(declared, key) == 0", "count_id(declared, key) != 1",
           ("Writfold.Core.AssetFields.field_problem_loop_spec",)),
    Mutant("fields-skip-last", "ontology/asset_fields.rs",
           "while i < supplied.len()", "while i + 1 < supplied.len()",
           ("Writfold.Core.AssetFields.field_problem_loop_spec",)),
    Mutant("fields-duplicate-first", "ontology/asset_fields.rs",
           "if count_id(protected, key) > 0 {", "if count_id(supplied, key) > 1 {\n"
           "            return Some(Problem::Duplicate(i));\n        }\n"
           "        if count_id(protected, key) > 0 {",
           ("Writfold.Core.AssetFields.field_problem_loop_spec",)),
    Mutant("fields-refuse-singleton", "ontology/asset_fields.rs",
           "if !listed ||", "if supplied.len() == 1 || !listed ||",
           ("Writfold.Core.AssetFields.field_problem_spec",)),
    # #110: permutation of whole steps
    Mutant("route-other-index", "route.rs",
           "if order[i] == source", "if order[i] != source",
           ("Writfold.Core.Route.listed_spec",)),
    Mutant("route-missing", "route.rs",
           "if slots.len() != order.len() {\n        return false;",
           "if slots.len() != order.len() {\n        return slots.len() > order.len();",
           ("Writfold.Core.Route.permutation_spec",)),
    Mutant("route-extra", "route.rs",
           "slots.len() != order.len()", "slots.len() > order.len()",
           ("Writfold.Core.Route.permutation_spec",)),
    Mutant("route-repeat", "route.rs",
           "if !listed(order, i)", "if !listed(order, i) && i == 0",
           ("Writfold.Core.Route.permutation_loop_spec",)),
    Mutant("route-out-of-bounds", "route.rs",
           "if source >= slots.len()", "if source > slots.len()",
           ("Writfold.Core.Route.permutation_loop_spec",)),
    Mutant("route-cross-root", "route.rs",
           "if slots[source].0 != root", "if slots[source].0 != root && fixed",
           ("Writfold.Core.Route.permutation_loop_spec",)),
    Mutant("route-move-fixed", "route.rs",
           "if fixed && source != i", "if fixed && source < i",
           ("Writfold.Core.Route.permutation_loop_spec",)),
    Mutant("route-identity-only", "route.rs",
           "if fixed && source != i", "if source != i",
           ("Writfold.Core.Route.permutation_loop_spec",)),
)

# What a mutant's build elaborates: the theorems (`[gate] mutant_roots` in
# proofs/claims.toml names the same file, #361), and the translation files the
# mutant changed. Not `Audit`: it imports `Writfold`, so it cannot elaborate
# under a mutant that is killed, and no verdict has depended on it.
ROOT_TARGET = "Writfold"


def changed_files(fresh: Path, committed: Path) -> list[str]:
    """The translation files (relative to proofs/, `Extracted/...`) that
    differ between the mutated translation and the committed one: added,
    removed or with other bytes (#361)."""
    def files(root: Path) -> dict[str, bytes]:
        return {p.relative_to(root).as_posix(): p.read_bytes() for p in root.rglob("*.lean")}
    new, old = files(fresh), files(committed)
    return sorted(f"Extracted/{path}" for path in set(new) | set(old) if new.get(path) != old.get(path))


def traces(project: Path) -> dict[str, bytes]:
    """Lake's trace of every built Lean module of the project, by source path
    (`Writfold/Gate.lean`): rewritten when, and only when, Lake rebuilds it."""
    lib = project / ".lake" / "build" / "lib" / "lean"
    if not lib.is_dir():
        return {}
    return {p.relative_to(lib).with_suffix(".lean").as_posix(): p.read_bytes() for p in lib.rglob("*.trace")}


def report(name: str, changed: list[str], rebuilt: list[str]) -> None:
    """What the mutant changed and what Lake rebuilt under it, for
    proofs/tauten_gate.py: tauten binds the verdict to the import cone of
    `changed` and checks `rebuilt` against that cone (#361)."""
    print(f"MUTANT-FILES {name} {json.dumps({'changed': changed, 'rebuilt': rebuilt}, sort_keys=True)}", flush=True)


def calibrate(mutant: Mutant, scratch: Path) -> None:
    crate = scratch / "crate"
    shutil.copytree(KERNEL, crate, ignore=shutil.ignore_patterns("target"))
    source = crate / "src" / mutant.file
    text = source.read_text()
    if text.count(mutant.before) != 1:
        raise SystemExit(f"FAIL {mutant.name}: mutation site does not match exactly once")
    source.write_text(text.replace(mutant.before, mutant.after))

    extraction = run(["sh", str(PROOFS / "extract.sh"), str(crate), str(scratch / "Extracted")], ROOT,
                     step="extract")
    if extraction.returncode != 0:
        print(extraction.stdout)
        raise SystemExit(f"FAIL {mutant.name}: the mutated kernel did not translate")
    changed = changed_files(scratch / "Extracted", PROOFS / "Extracted")

    project = scratch / "proofs"
    project.mkdir()
    for name in ("lakefile.toml", "lean-toolchain", "lake-manifest.json", "Writfold.lean", "Calculus.lean"):
        shutil.copy2(PROOFS / name, project / name)
    shutil.copytree(PROOFS / "Writfold", project / "Writfold")
    shutil.copytree(PROOFS / "Calculus", project / "Calculus")
    shutil.copytree(scratch / "Extracted", project / "Extracted")
    (project / ".lake").mkdir()
    os.symlink(PROOFS / ".lake" / "packages", project / ".lake" / "packages")
    # The passing build's outputs (#95): Lake rebuilds a module only when its
    # source or an import changed, so the theorem files that import only
    # modules the mutant left byte-identical elaborate exactly as they did
    # there, and are not re-elaborated. A real copy: Lake rewrites in place.
    if (PROOFS / ".lake" / "build").is_dir():
        shutil.copytree(PROOFS / ".lake" / "build", project / ".lake" / "build", symlinks=True)

    before = traces(project)
    # Each changed translation file is named too, so it type-checks even if
    # no theorem file imports it.
    modules = [path.removesuffix(".lean").replace("/", ".") for path in changed
               if (project / path).is_file()]
    build = run(["lake", "build", ROOT_TARGET, *modules], project)
    after = traces(project)
    rebuilt = sorted({path for path, trace in after.items() if before.get(path) != trace}
                     | failing_files(build.stdout, project))
    report(mutant.name, changed, rebuilt)
    if build.returncode == 0:
        raise SystemExit(f"FAIL {mutant.name}: the proofs still build against the mutated kernel")
    failures, unattributed = failing_theorems(build.stdout, project)
    if unattributed:
        print(build.stdout)
        raise SystemExit(f"FAIL {mutant.name}: errors outside the theorem files: {unattributed}")
    expected = set(mutant.fails)
    if not failures or not expected <= failures:
        print(build.stdout)
        print(f"attributed failures: {sorted(failures)}")
        raise SystemExit(f"FAIL {mutant.name}: expected {sorted(expected)} to fail, got {sorted(failures)}")
    if failures - expected:
        print(build.stdout)
        raise SystemExit(f"FAIL {mutant.name}: unexpected failing theorems {sorted(failures - expected)}")
    print(f"calibration: {mutant.name} rejected by {', '.join(sorted(failures))}", flush=True)


def unclaimed() -> list[str]:
    """Theorems a mutant names that the axiom audit does not require: a
    rename would then pass the audit and be caught only here."""
    claims = set(re.findall(r"``([\w.]+)", (PROOFS / "Audit.lean").read_text()))
    named = {name for m in MUTANTS for name in m.fails}
    return sorted(named - claims)


def bad_sites() -> list[str]:
    """Each mutant whose site does not occur exactly once in its kernel file,
    and each name two mutants share (a selection by name would be ambiguous).

    A static pre-flight (#92): calibration refuses such a mutant only after
    copying and building, so a drifted site used to cost a whole run. The
    calculus's core mutants have their own (laws/core_mutants.py, #361).
    """
    bad = []
    seen: set[str] = set()
    for m in MUTANTS:
        if m.name in seen:
            bad.append(f"{m.name}: the name is used by two mutants")
        seen.add(m.name)
    for mutant in MUTANTS:
        source = KERNEL / "src" / mutant.file
        count = source.read_text().count(mutant.before) if source.is_file() else 0
        if count != 1:
            bad.append(f"FAIL {mutant.name}: mutation site does not match exactly once ({count} matches)")
    return bad


def defined_at(commit: str) -> dict[str, tuple] | None:
    """Each kernel mutant's definition in proofs/mutants.py at `commit`, read
    without running that file; None when Git cannot show it."""
    shown = subprocess.run(["git", "show", f"{commit}:proofs/mutants.py"], cwd=ROOT,
                           capture_output=True, text=True, check=False)
    if shown.returncode != 0:
        return None
    found = {}
    for node in ast.parse(shown.stdout).body:
        if isinstance(node, ast.Assign) and any(isinstance(t, ast.Name) and t.id == "MUTANTS" for t in node.targets):
            for call in getattr(node.value, "elts", []):
                if isinstance(call, ast.Call) and getattr(call.func, "id", None) == "Mutant":
                    name, *rest = (ast.literal_eval(arg) for arg in call.args)
                    found[name] = tuple(rest)
    return found


def changed_since_record() -> list[str]:
    """The mutants new or changed since the committed record (#364), in
    definition order: named by a claim but by no recorded claim, defined otherwise than
    in proofs/mutants.py at the record's commit, or listed by a claim whose
    entry in proofs/claims.toml differs from the record's (or that the
    record lacks). Only an order for proofs/mutants.py --first: it decides
    no verdict, and a mutant missed here still runs."""
    try:
        record = json.loads((PROOFS / "claims.json").read_text())
    except (OSError, json.JSONDecodeError):
        print("no committed record: no mutant runs first", file=sys.stderr)
        return []
    recorded = {(c["file"], c["function"]): c for c in record.get("claims", [])}
    plan = tomllib.loads((PROOFS / "claims.toml").read_text())
    claimed = {name for c in plan.get("claim", []) for name in c.get("mutants", [])}
    first = claimed - {name for c in recorded.values() for name in c.get("mutants", [])}
    for claim in plan.get("claim", []):
        old = recorded.get((claim["file"], claim["function"]))
        if old is None or any(old.get(key) != claim.get(key) for key in ("lean", "theorems", "total", "mutants")):
            first |= set(claim.get("mutants", []))
    before = defined_at(record.get("commit") or "")
    if before is None:
        print(f"proofs/mutants.py at {record.get('commit')!r} is not in this clone: "
              "definitions are not compared", file=sys.stderr)
    else:
        first |= {m.name for m in MUTANTS if before.get(m.name) != (m.file, m.before, m.after, m.fails)}
    return [m.name for m in MUTANTS if m.name in first]


def first_selection(argv: list[str]) -> tuple[set[str], list[str]]:
    """`--first a,b` before the other arguments, else WRITFOLD_MUTANTS_FIRST
    (set by scripts/release claims, passed into the container by
    proofs/tauten-gate.sh): the mutants to run first, stopping on their
    first failure (#364). The rest of the arguments select as before."""
    if argv[:1] == ["--first"]:
        if len(argv) < 2:
            raise SystemExit("usage: --first NAME[,NAME...] [--only NAME[,NAME...] | NAME...]")
        names, argv = argv[1], argv[2:]
    else:
        names = os.environ.get("WRITFOLD_MUTANTS_FIRST", "")
    first = {n for n in names.split(",") if n}
    if unknown := first - {m.name for m in MUTANTS}:
        raise SystemExit(f"unknown mutant(s) to run first: {sorted(unknown)}")
    return first, argv


def main() -> None:
    if sys.argv[1:] == ["--changed"]:
        print(",".join(changed_since_record()))
        return
    if missing := unclaimed():
        raise SystemExit(f"FAIL: theorems named by mutants are not audited claims: {missing}")
    first, argv = first_selection(sys.argv[1:])
    only_sites, selected = selection(argv)
    if bad := bad_sites():
        for line in bad:
            print(line, flush=True)
        raise SystemExit(f"FAIL: {len(bad)} mutant site(s) do not match exactly once")
    if only_sites:
        print(f"MUTANT_SITES ok ({len(MUTANTS)})", flush=True)
        return
    mutants = [m for m in MUTANTS if selected is None or m.name in selected]
    if selected and len(mutants) != len(selected):
        raise SystemExit(f"unknown mutant(s): {sorted(selected - {m.name for m in mutants})}")
    # Each calibrates in its own scratch copy, so they run side by side, each
    # worker on its own CPU set (proofs/lean_build.py, #363); the outcome does
    # not depend on order. The new and changed mutants run first and stop the
    # run on their first failure (#364); the others run every one even after
    # a failure, so one gate run reports them all.
    def one(mutant: Mutant) -> None:
        with tempfile.TemporaryDirectory(prefix=f"mutant-{mutant.name}-") as directory:
            calibrate(mutant, Path(directory))

    lead = sorted(first & {m.name for m in mutants})
    shape = f"{len(slices()[0] or [])} CPUs each" if PIN else "unpinned"
    print(f"mutants: {len(mutants)} on {JOBS} workers, {shape}; "
          f"first {len(lead)}: {','.join(lead) or 'none'}", flush=True)
    failed, skipped = calibrate_all(mutants, lambda m: m.name, one, first)
    if failed or skipped:
        raise SystemExit(f"FAIL: {len(failed)} mutant(s) not calibrated: {failed}; "
                         f"{len(skipped)} not run (a failing run records nothing)")
    print(f"PROOF_CALIBRATIONS={len(mutants)}", flush=True)


if __name__ == "__main__":
    main()
