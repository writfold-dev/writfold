use super::*;
use crate::gate::def::Definition;

fn pinned(given: &str, commit: &str) -> Pinned {
    Pinned {
        given: given.into(),
        commit: commit.into(),
    }
}

fn present(name: &str, resolved: Resolved) -> Present {
    Present([(name.to_owned(), resolved)].into_iter().collect())
}

const GATE: &str = "schema = \"writfold-gate/1\"\nid = \"changed\"\nversion = 1\nclass = \"mechanical\"\nargv = [\"sh\", \"-c\", \"true\"]\ntimeout_seconds = 60\nscope = [\"src/**\"]\n";

fn read(text: &str) -> std::result::Result<Definition, String> {
    let nowhere = std::path::Path::new("/nonexistent/.writfold/gates");
    crate::gate::def::parse(text, "changed", crate::gate::def::Origin::Kb, nowhere)
        .map_err(|e| e.to_string())
}

fn with_base(base: &str) -> String {
    GATE.replace(
        "version = 1\n",
        &format!("version = 1\nbase = \"{base}\"\n"),
    )
    .replace("\"true\"", "\"true {base}\"")
}

fn declares(base: Option<&str>) -> std::result::Result<Definition, String> {
    read(&base.map_or_else(|| GATE.to_owned(), with_base))
}

#[test]
fn the_key_and_the_placeholder_go_together_and_only_on_a_command_gate()
-> std::result::Result<(), String> {
    let d = declares(Some("origin/main"))?;
    assert_eq!(d.base.as_deref(), Some("origin/main"));
    assert_ne!(d.digest, declares(None)?.digest);
    assert_ne!(d.digest, declares(Some("origin/other"))?.digest);
    // `{base}` without the key.
    assert!(read(&GATE.replace("\"true\"", "\"{base}\"")).is_err());
    // The key with no `{base}` in argv.
    assert!(read(&GATE.replace("version = 1\n", "version = 1\nbase = \"origin/main\"\n")).is_err());
    // Not a revision.
    assert!(read(&with_base("--all")).is_err());
    assert!(read(&with_base("a b")).is_err());
    // Another class, a candidate gate.
    let attested = "schema = \"writfold-gate/1\"\nid = \"changed\"\nversion = 1\nclass = \"attested\"\nbase = \"main\"\nscope = [\"src/**\"]\n";
    assert!(read(attested).is_err());
    let candidate = with_base("main").replace(
        "scope = [\"src/**\"]\n",
        "scope = [\"src/**\"]\nsubject = \"candidate\"\n",
    );
    assert!(read(&candidate).is_err());
    Ok(())
}

#[test]
fn a_revision_is_one_word_and_never_an_option() {
    for good in [
        "origin/main",
        "v1.0",
        "91c2d0a41f3e",
        "HEAD~3",
        "refs/heads/a",
    ] {
        assert!(is_revision(good), "{good}");
    }
    for bad in ["", "-x", "--all", "a b", "a\tb", "a\nb", "a\u{0}b"] {
        assert!(!is_revision(bad), "{bad:?}");
    }
}

#[test]
fn only_a_declared_base_enters_the_digest_line() {
    assert_eq!(canonical(None), "");
    assert_eq!(canonical(Some("origin/main")), "base=origin/main\n");
}

#[test]
fn a_base_that_resolves_to_the_recorded_commit_holds() -> std::result::Result<(), String> {
    let d = declares(Some("origin/main"))?;
    let was = pinned("origin/main", "91c2d0a41f3e");
    let same = present("origin/main", Resolved::One("91c2d0a41f3e".into()));
    let j = judge(&d, Some(&was), &same);
    assert!(j.holds());
    assert_eq!(j.unheld(), None);
    Ok(())
}

#[test]
fn a_moved_base_names_both_commits_and_an_unresolved_one_its_reason()
-> std::result::Result<(), String> {
    let d = declares(Some("origin/main"))?;
    let was = pinned("origin/main", "91c2d0a41f3e1111");
    let moved = present("origin/main", Resolved::One("5d0e77c2a9b12222".into()));
    let j = judge(&d, Some(&was), &moved);
    assert!(!j.holds());
    assert_eq!(
        j.unheld().as_deref(),
        Some("base origin/main [moved: was 91c2d0a41f3e, now 5d0e77c2a9b1]")
    );
    let gone = present("origin/main", Resolved::Not("unknown revision".into()));
    let j = judge(&d, Some(&was), &gone);
    assert!(!j.holds());
    assert_eq!(
        j.unheld().as_deref(),
        Some("base origin/main [unresolved: unknown revision]")
    );
    // A reader that resolved nothing never reads the base as held.
    let j = judge(&d, Some(&was), &Present::default());
    assert!(!j.holds());
    Ok(())
}

#[test]
fn the_definition_decides_whether_a_pin_is_needed() -> std::result::Result<(), String> {
    let was = pinned("origin/main", "91c2");
    let same = present("origin/main", Resolved::One("91c2".into()));
    // Declared, receipt records none.
    let j = judge(&declares(Some("origin/main"))?, None, &same);
    assert!(!j.holds());
    // Recorded, but the definition declares none.
    let j = judge(&declares(None)?, Some(&was), &same);
    assert!(!j.holds());
    // Neither: nothing to hold.
    assert!(judge(&declares(None)?, None, &Present::default()).holds());
    Ok(())
}

#[test]
fn the_gate_row_shows_the_name_and_a_short_commit() {
    assert_eq!(word(None), "");
    let was = pinned("origin/release-2", "91c2d0a41f3e1111");
    assert_eq!(word(Some(&was)), " base=origin/release-2@91c2d0a41f3e");
}
