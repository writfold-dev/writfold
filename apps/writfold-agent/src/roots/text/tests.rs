use super::*;
use std::os::unix::fs::{PermissionsExt, symlink};
use writfold_runtime::fs::FsError;
use writfold_runtime::testdir::Dir;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn changed() -> io::Error {
    io::Error::other(FsError::ChangedSource)
}

#[test]
fn a_file_that_changes_while_read_is_read_again_and_then_refused() {
    let file = Path::new("/nowhere/harness.toml");
    let mut reads = 0;
    let saved = text_by(file, |_| {
        reads += 1;
        match reads {
            1 | 2 => Err(changed()),
            _ => Ok("held".to_owned()),
        }
    });
    assert_eq!((saved, reads), (Ok(Some("held".to_owned())), 3));

    let mut reads = 0;
    let moving = text_by(file, |_| {
        reads += 1;
        Err(changed())
    });
    assert_eq!(reads, TRIES);
    let why = moving.err().unwrap_or_default();
    assert!(why.starts_with("/nowhere/harness.toml: "), "{why}");
    assert!(why.contains("changed"), "{why}");
}

#[test]
fn only_where_nothing_stands_is_there_no_file() {
    let file = Path::new("/nowhere/harness.toml");
    let of = |kind: ErrorKind| text_by(file, |_| Err(io::Error::from(kind)));
    assert_eq!(of(ErrorKind::NotFound), Ok(None));
    assert_eq!(of(ErrorKind::NotADirectory), Ok(None));
    for kind in [
        ErrorKind::PermissionDenied,
        ErrorKind::InvalidData,
        ErrorKind::InvalidInput,
        ErrorKind::IsADirectory,
        ErrorKind::FileTooLarge,
        ErrorKind::Other,
    ] {
        assert!(of(kind).is_err(), "{kind:?}");
    }
}

#[test]
fn what_stands_there_and_does_not_read_is_refused_and_named() -> TestResult {
    let dir = Dir::new("file-text")?;
    let at = |name: &str| dir.join(name);
    std::fs::create_dir(at("folder"))?;
    std::fs::write(at("latin"), [0xff, 0xfe])?;
    std::fs::write(at("shut"), "held")?;
    std::fs::set_permissions(at("shut"), std::fs::Permissions::from_mode(0o000))?;
    symlink("loop", at("loop"))?;
    let mut refused = vec!["folder", "latin", "loop"];
    // Root reads what no permission is given for.
    if std::fs::read(at("shut")).is_err() {
        refused.push("shut");
    }
    for name in refused {
        let why = file_text(&at(name)).err().ok_or(name)?;
        assert!(why.contains(name), "{why}");
    }
    assert_eq!(file_text(&at("none")), Ok(None));
    assert_eq!(file_text(&at("latin/below")), Ok(None));
    Ok(())
}

#[test]
fn a_file_that_does_not_read_records_and_asks_nothing() {
    use crate::standings::{asks, loads_instructions, records};
    let Ok(dir) = Dir::new("unread") else {
        return;
    };
    let project = dir.join("project.toml");
    assert!(records(None, std::slice::from_ref(&project)));
    assert!(asks(None, std::slice::from_ref(&project)));
    std::fs::create_dir(&project).ok();
    assert!(!records(None, std::slice::from_ref(&project)));
    assert!(!asks(None, std::slice::from_ref(&project)));
    let mine = dir.join(".config/writfold/harness.toml");
    std::fs::create_dir_all(&mine).ok();
    assert!(!records(Some(dir.path()), &[]));
    assert!(!asks(Some(dir.path()), &[]));
    assert!(!loads_instructions(Some(dir.path())));
}

#[test]
fn a_link_that_leads_nowhere_is_refused_and_named() -> TestResult {
    let dir = Dir::new("file-text-link")?;
    let at = |name: &str| dir.join(name);
    symlink("moved/harness.toml", at("harness.toml"))?;
    let why = file_text(&at("harness.toml"))
        .err()
        .ok_or("taken as absent")?;
    assert!(
        why.contains("harness.toml is a link to moved/harness.toml"),
        "{why}"
    );

    // The folder that holds it is the link.
    symlink("dotfiles", at("config"))?;
    let why = file_text(&at("config/harness.toml"))
        .err()
        .ok_or("absent")?;
    assert!(why.contains("config is a link to dotfiles"), "{why}");
    std::fs::write(at("plain"), "held")?;
    symlink("plain", at("to-file"))?;
    assert!(file_text(&at("to-file/harness.toml")).is_err());

    // A linked folder that is there and holds no file has no entry.
    std::fs::create_dir(at("dotfiles"))?;
    assert_eq!(file_text(&at("config/harness.toml")), Ok(None));
    Ok(())
}
