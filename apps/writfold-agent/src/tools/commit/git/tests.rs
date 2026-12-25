//! What runs with no claim, and which claim a write takes (#1430).
use super::{changes, reading};
use writfold_harness::claim::Claimed;
use writfold_harness::wants::Act;

#[test]
fn only_a_reading_command_runs_with_no_claim() {
    for read in [
        &["diff", "--stat"][..],
        &["log", "-1"],
        &["rev-parse", "HEAD"],
        &["config", "--list"],
        &["symbolic-ref", "--short", "-q", "HEAD"],
    ] {
        assert!(reading(read), "{read:?}");
    }
    for write in [
        &["add", "a"][..],
        &["commit", "-m", "x"],
        &["config", "user.name", "x"],
        &["symbolic-ref", "HEAD", "refs/heads/x"],
        &["diff", "--output=f"],
        &["log", "--output", "f"],
        &["diff", "--outp=f"],
    ] {
        assert!(!reading(write), "{write:?}");
    }
}

#[test]
fn a_claim_to_another_act_does_not_write() {
    assert!(changes(&Claimed::unchecked(Act::Commit)).is_ok());
    assert!(changes(&Claimed::unchecked(Act::Write)).is_ok());
    for act in [Act::Read, Act::Run, Act::Kb, Act::Fetch] {
        let said = changes(&Claimed::unchecked(act)).err().unwrap_or_default();
        assert!(said.contains("is not one to"), "{act:?}: {said}");
    }
}
