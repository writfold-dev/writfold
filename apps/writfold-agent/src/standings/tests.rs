//! The harness files' standings (#550): a project file can only narrow.
use super::*;
use std::fs;

fn file(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let text = format!("schema = \"writfold-harness/1\"\n{body}");
    fs::write(&path, text).ok();
    path
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("wf-standings-{name}-{}", std::process::id()));
    let _ = fs::create_dir_all(&dir);
    dir
}

#[test]
fn the_defaults_hold_changes_and_ask_for_reach() {
    let got = for_session(&[], None).unwrap_or_default();
    assert_eq!(got.change, Standing::Held);
    for asked in [
        got.network,
        got.folders,
        got.deliver,
        got.publish,
        got.outside,
    ] {
        assert_eq!(asked, Standing::Ask);
    }
}

#[test]
fn a_project_can_ask_or_turn_off_and_the_operator_can_hold() {
    let dir = scratch("narrow");
    let project = file(
        &dir,
        "p/harness.toml",
        "[effects]\nchange = \"ask\"\npublish = \"off\"\n",
    );
    let home = dir.join("home");
    file(
        &home,
        ".config/writfold/harness.toml",
        "[effects]\nnetwork = \"held\"\npublish = \"held\"\n",
    );
    let got = for_session(&[project], Some(&home)).unwrap_or_default();
    assert_eq!(
        got.change,
        Standing::Ask,
        "the project narrowed a held effect"
    );
    assert_eq!(
        got.network,
        Standing::Held,
        "the operator holds the network"
    );
    assert_eq!(got.publish, Standing::Off, "off beats the operator's held");
}

#[test]
fn a_project_that_says_held_is_refused_and_names_its_line() {
    let dir = scratch("held");
    let project = file(&dir, "harness.toml", "[effects]\nnetwork = \"held\"\n");
    let why = for_session(&[project], None).err().unwrap_or_default();
    assert!(
        why.contains("line 3") && why.contains("can only narrow"),
        "{why}"
    );
}

#[test]
fn outside_is_never_held_in_any_file_and_unknown_things_are_refused() {
    let dir = scratch("outside");
    let home = dir.join("home");
    file(
        &home,
        ".config/writfold/harness.toml",
        "[effects]\noutside = \"held\"\n",
    );
    let why = for_session(&[], Some(&home)).err().unwrap_or_default();
    assert!(why.contains("never held"), "{why}");
    let project = file(&dir, "p.toml", "[effects]\nbogus = \"ask\"\n");
    assert!(for_session(&[project], None).is_err());
    let broken = dir.join("broken.toml");
    fs::write(
        &broken,
        "schema = \"writfold-harness/1\"\n[effects]\nnetwork ask\n",
    )
    .ok();
    let why = for_session(&[broken], None).err().unwrap_or_default();
    assert!(why.contains("line 3"), "{why}");
}

#[test]
fn a_project_names_commands_that_never_run_outside() {
    let dir = scratch("never");
    let project = file(
        &dir,
        "harness.toml",
        "[outside]\nnever = [\"git push\", \"rm\"]\n",
    );
    let got = for_session(&[project], None).unwrap_or_default();
    assert_eq!(got.never_outside.len(), 2);
    assert_eq!(got.never_outside[0], ["git", "push"]);
}
