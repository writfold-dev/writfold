//! `[tasks]` (#989) in the two files.
use super::*;

#[test]
fn a_project_can_lower_the_limits_of_tasks_and_cannot_raise_one() {
    let dir = scratch("tasks");
    let home = dir.join("home");
    file(
        &home,
        ".config/writfold/harness.toml",
        "[tasks]\nsession = 6\nagent = 3\nhours = 12\nwakes = 2\n",
    );
    let raising = file(
        &dir,
        "a/harness.toml",
        "[tasks]\nsession = 9\nagent = 9\nhours = 24\nwakes = 9\nwake = true\n",
    );
    let got = for_session(&[raising], Some(&home))
        .unwrap_or_default()
        .tasks;
    assert_eq!(
        (got.session, got.agent, got.hours, got.wakes, got.wake),
        (6, 3, 12, 2, true)
    );
    let lowering = file(
        &dir,
        "b/harness.toml",
        "[tasks]\nsession = 1\nagent = 1\nhours = 1\nwakes = 0\nwake = false\n",
    );
    let got = for_session(&[lowering], Some(&home))
        .unwrap_or_default()
        .tasks;
    assert_eq!(
        (got.session, got.agent, got.hours, got.wakes, got.wake),
        (1, 1, 1, 0, false)
    );
    file(
        &home,
        ".config/writfold/harness.toml",
        "[tasks]\nwake = false\n",
    );
    let on = file(&dir, "c/harness.toml", "[tasks]\nwake = true\n");
    let got = for_session(&[on], Some(&home)).unwrap_or_default().tasks;
    assert!(!got.wake, "a project turned waking on");
    for wrong in ["hours = 25", "hours = 0", "wake = 1", "wakes = -1"] {
        let bad = file(&dir, "d/harness.toml", &format!("[tasks]\n{wrong}\n"));
        assert!(for_session(&[bad], None).is_err(), "{wrong}");
    }
}
