//! Integration tests for followed flows (#1883), similar-places verification
//! (#1884), guideline `applies_to` (#1885), flows in flows / host steps /
//! deadlock lint (#1886), and sealed gates (#1889).
mod compose;
mod flows;
mod helpers;
mod learn;
mod sealed;
mod settled;

use helpers::TestResult;

#[test]
fn ways_into_flow_explicit_none_and_leaving_rules() -> TestResult {
    flows::test_ways_into_flow()
}

#[test]
fn pipeline_loses_mark_on_moved_subject_monotone_tightening_and_end_account() -> TestResult {
    flows::test_pipeline_and_account()
}

#[test]
fn similar_places_checks_exists_hits_and_present_bytes_and_marks_partial() -> TestResult {
    flows::test_similar_places()
}

#[test]
fn guidelines_applies_to_per_file_reowed_on_change_and_lint_coverage() -> TestResult {
    flows::test_guidelines_applies_to()
}

#[test]
fn sealed_gate_write_protection_void_on_edit_caught_floor_and_retry_disclosure() -> TestResult {
    sealed::test_sealed_gates()
}

#[test]
fn flows_in_flows_unfolding_and_host_step_skill_and_gate_timing() -> TestResult {
    compose::test_flows_in_flows_and_host_steps()
}

#[test]
fn flow_cycle_deadlock_and_subject_undo_lint_diagnostics() -> TestResult {
    compose::test_cycle_deadlock_and_subject_undo_lint()
}

#[test]
fn deliver_code_write_reopens_change_checks_and_named_next_step_is_allowed() -> TestResult {
    compose::test_deliver_write_reopens_checks_and_next_step_is_allowed()
}

#[test]
fn starter_learn_flow_replaces_retired_builtins_and_is_editable() -> TestResult {
    learn::test_starter_learn_flow_and_retired_builtins()
}

#[test]
fn model_findings_never_settle_flow_requirements_and_moved_subject_stales_settled() -> TestResult {
    settled::test_findings_never_settle_and_moved_subject_stales_settled()
}

#[test]
fn reflection_proposes_flow_change_leaving_active_flow_unchanged_until_operator_accepts()
-> TestResult {
    learn::test_reflection_proposes_flow_change_until_operator_accepts()
}
