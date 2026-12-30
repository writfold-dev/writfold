//! Integration tests for followed flows (#1883), similar-places verification
//! (#1884), guideline `applies_to` (#1885), and sealed gates (#1889).
mod flows;
mod helpers;
mod sealed;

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
