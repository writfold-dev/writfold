//! What is offered, kept and bound (#956).
use super::{Met, Shared, question};
use crate::roots::Roots;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use writfold_harness::id::CallId;

type TestResult = Result<(), Box<dyn std::error::Error>>;

struct At {
    _dir: writfold_runtime::testdir::Dir,
    home: PathBuf,
    tree: PathBuf,
}

fn at(name: &str) -> Result<At, std::io::Error> {
    let dir = writfold_runtime::testdir::Dir::new(&format!("offer-{name}"))?;
    let root = std::fs::canonicalize(&dir)?;
    let (home, tree) = (root.join("home"), root.join("home/work/tree"));
    std::fs::create_dir_all(&tree)?;
    Ok(At {
        _dir: dir,
        home,
        tree,
    })
}

fn program(file: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(file.parent().unwrap_or(file))?;
    std::fs::write(file, "#!/bin/sh\nexit 1\n")?;
    std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755))
}

fn session(at: &At, present: bool) -> Shared {
    let shared = Shared::default();
    shared.open(Roots::default(), Some(at.home.clone()), &at.tree);
    shared.present(present);
    shared
}

/// The question a miss of `file` leaves, if any.
fn asked(shared: &Shared, call: u64, file: &Path) -> Option<String> {
    shared.met(CallId(call), "gh", file);
    Some(shared.ask_about(CallId(call))?.text)
}

fn kept(at: &At) -> String {
    std::fs::read_to_string(at.home.join(".config/writfold/added-tool-roots")).unwrap_or_default()
}

#[test]
fn a_yes_binds_the_folder_and_the_next_session_has_it() -> TestResult {
    let at = at("yes")?;
    let gh = at.home.join(".local/bin/gh");
    program(&gh)?;
    let shared = session(&at, true);
    let words = asked(&shared, 1, &gh).ok_or("asked")?;
    assert_eq!(
        words,
        "gh is installed at ~/.local/bin, which commands cannot see. Show that folder read-only in this project, until you remove it?"
    );
    assert!(shared.now().bind.is_empty(), "asked is not yet yes");
    assert!(kept(&at).is_empty());
    let said = shared.answer(&words, "Yes").ok_or("ours")?;
    assert!(
        said.starts_with("~/.local/bin shown read-only in this project"),
        "{said}"
    );
    let folder = at.home.join(".local/bin");
    assert_eq!(shared.now().path, std::slice::from_ref(&folder));
    assert_eq!(
        kept(&at),
        format!("{}\t{}\n", at.tree.display(), folder.display())
    );
    let next = session(&at, true);
    assert_eq!(next.now().bind, [folder]);
    let other = Shared::default();
    other.open(
        Roots::default(),
        Some(at.home.clone()),
        &at.home.join("work"),
    );
    assert!(other.now().bind.is_empty(), "another project has its own");
    Ok(())
}

#[test]
fn a_path_that_would_split_a_line_is_not_written() -> TestResult {
    let at = at("control")?;
    let folder = at.home.join("bin");
    for bad in ["a\nb", "a\tb", "a\rb"] {
        let odd = at.home.join(bad);
        assert!(super::keep(&at.home, &odd, std::slice::from_ref(&folder), true).is_err());
        assert!(super::keep(&at.home, &at.tree, &[folder.clone(), odd], true).is_err());
    }
    assert!(
        kept(&at).is_empty(),
        "nothing of a refused answer is written"
    );
    super::keep(&at.home, &at.tree, std::slice::from_ref(&folder), true)?;
    assert_eq!(kept(&at).lines().count(), 1);
    Ok(())
}

#[test]
fn a_no_binds_nothing_and_is_not_asked_again() -> TestResult {
    let at = at("no")?;
    let gh = at.home.join(".local/bin/gh");
    program(&gh)?;
    let shared = session(&at, true);
    let words = asked(&shared, 1, &gh).ok_or("asked")?;
    let said = shared.answer(&words, "No").ok_or("ours")?;
    assert!(said.starts_with("nothing was added"), "{said}");
    assert_eq!(asked(&shared, 2, &gh), None);
    assert!(matches!(shared.met(CallId(3), "gh", &gh), Met::Hidden(_)));
    assert!(shared.now().bind.is_empty() && kept(&at).is_empty());
    assert_eq!(shared.answer("another question", "Yes"), None);
    Ok(())
}

#[test]
fn two_calls_of_one_step_ask_once() -> TestResult {
    let at = at("twice")?;
    let gh = at.home.join(".local/bin/gh");
    program(&gh)?;
    let shared = session(&at, true);
    shared.met(CallId(1), "gh", &gh);
    shared.met(CallId(2), "gh", &gh);
    assert!(shared.ask_about(CallId(1)).is_some());
    assert!(shared.ask_about(CallId(2)).is_none());
    Ok(())
}

#[test]
fn with_no_operator_nothing_is_asked_or_kept() -> TestResult {
    let at = at("alone")?;
    let gh = at.home.join(".local/bin/gh");
    program(&gh)?;
    let shared = session(&at, false);
    assert_eq!(asked(&shared, 1, &gh), None);
    assert!(kept(&at).is_empty());
    Ok(())
}

#[test]
fn a_link_names_both_folders() -> TestResult {
    let at = at("link")?;
    let real = at.home.join("apps/gh/bin/gh");
    program(&real)?;
    let link = at.home.join(".local/bin/gh");
    std::fs::create_dir_all(at.home.join(".local/bin"))?;
    symlink("../../apps/gh/bin/gh", &link)?;
    let shared = session(&at, true);
    let words = asked(&shared, 1, &link).ok_or("asked")?;
    assert!(
        words.contains("~/.local/bin, a link into ~/apps/gh/bin"),
        "{words}"
    );
    shared.answer(&words, "Yes");
    assert_eq!(shared.now().bind.len(), 2);
    Ok(())
}

#[test]
fn home_the_tree_and_a_sign_in_are_never_offered() -> TestResult {
    let at = at("never")?;
    let shared = session(&at, true);
    for (call, path) in [
        (1, "gh"),
        (2, "work/gh"),
        (3, ".config/tool/bin/gh"),
        (4, ".local/gh"),
        (5, ".ssh/gh"),
        (6, "signed/gh"),
    ] {
        let file = at.home.join(path);
        program(&file)?;
        if path.starts_with("signed") {
            std::fs::write(at.home.join("signed/auth.json"), "{}")?;
        }
        assert_eq!(
            shared.met(CallId(call), "gh", &file),
            Met::Nothing,
            "{path}"
        );
        assert_eq!(shared.ask_about(CallId(call)), None, "{path}");
    }
    Ok(())
}

#[test]
fn a_kept_folder_that_changed_is_not_bound() -> TestResult {
    let at = at("changed")?;
    let gh = at.home.join(".local/bin/gh");
    program(&gh)?;
    let shared = session(&at, true);
    let words = asked(&shared, 1, &gh).ok_or("asked")?;
    shared.answer(&words, "Yes");
    std::fs::write(at.home.join(".local/bin/.netrc"), "")?;
    assert!(
        session(&at, true).now().bind.is_empty(),
        "it holds a sign-in"
    );
    std::fs::remove_file(at.home.join(".local/bin/.netrc"))?;
    std::fs::rename(at.home.join(".local/bin"), at.home.join("moved"))?;
    symlink(at.home.join(".ssh"), at.home.join(".local/bin"))?;
    std::fs::create_dir_all(at.home.join(".ssh"))?;
    assert!(session(&at, true).now().bind.is_empty(), "it is a link now");
    Ok(())
}

#[test]
fn the_question_is_the_hosts() {
    let asked = question("x?");
    assert!(asked.grant && asked.flaw().is_none());
}

mod beside;
mod first;
mod libs;
