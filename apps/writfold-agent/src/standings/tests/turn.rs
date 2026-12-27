//! What a turn may spend (#1581): a project file only lowers it.
use super::*;

/// The operator sets what a turn may spend; a project's file only lowers
/// it, and below twenty is no setting (#1581).
#[test]
fn a_project_can_only_lower_what_a_turn_may_spend() {
    let dir = scratch("turn");
    let home = dir.join("home");
    let project = |count: u64| {
        let body = format!("[turn]\nrequests = {count}\n");
        file(&dir, "p/harness.toml", &body)
    };
    let said = |home: &Path, project: &[PathBuf]| turn(Some(home), project);
    assert_eq!(said(&home, &[]), (None, "the default"));
    assert_eq!(said(&home, &[project(500)]), (None, "the default"));
    let lowered = (Some(40), "the project's harness.toml");
    assert_eq!(said(&home, &[project(40)]), lowered);
    file(
        &home,
        ".config/writfold/harness.toml",
        "[turn]\nrequests = 300\n",
    );
    assert_eq!(said(&home, &[]), (Some(300), "harness.toml"));
    assert_eq!(said(&home, &[project(500)]), (Some(300), "harness.toml"));
    assert_eq!(said(&home, &[project(40)]), lowered);
    assert!(for_session(&[project(19)], Some(&home)).is_err());
}
