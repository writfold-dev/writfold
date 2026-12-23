use super::*;
use writfold_runtime::testdir::Dir;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn place(name: &str) -> Result<(Dir, Place), Box<dyn std::error::Error>> {
    let dir = Dir::new(&format!("faults-{name}"))?;
    let kb = dir.join("kb");
    std::fs::create_dir_all(kb.join("inventory/assets"))?;
    let status = std::process::Command::new("git")
        .arg("-C")
        .arg(&kb)
        .args(["init", "-q"])
        .status()?;
    if !status.success() {
        return Err("git init failed".into());
    }
    let place = Place {
        off: false,
        cwd: kb.clone(),
        kb,
        session: "s-fault".to_owned(),
        clock: Some(1_800_000_000),
    };
    Ok((dir, place))
}

#[test]
fn a_fault_is_drafted_once_and_counted_and_holds_no_free_text() -> TestResult {
    let (_dir, place) = place("once")?;
    let at = ("apps/writfold-agent/src/tools/search.rs", 12);
    let first = drafted(&place, Class::Panic, at).ok_or("no draft")?;
    assert!(first.fresh);
    assert_eq!(first.record.about, "search");
    assert_eq!(first.record.by, "host");
    assert_eq!(
        first.record.got,
        "a panic at apps/writfold-agent/src/tools/search.rs:12"
    );
    let again = drafted(&place, Class::Panic, at).ok_or("no sighting")?;
    assert!(!again.fresh);
    assert_eq!(again.record.seen.len(), 2);
    // A place that is not Writfold's source is nowhere to put anything.
    for other in [
        "/home/someone/.cargo/registry/src/dep/src/lib.rs",
        "crates/x/../../secret.rs",
        "apps/a branch name.rs",
    ] {
        assert!(
            drafted(&place, Class::Panic, (other, 1)).is_none(),
            "{other}"
        );
    }
    Ok(())
}

#[test]
fn a_journal_that_failed_is_one_block_and_then_a_count() -> TestResult {
    let (_dir, place) = place("journal")?;
    let at = Location::caller();
    let block = || journal(&place, at);
    let shown = block().ok_or("no block")?;
    let View::Injected { source, .. } = shown else {
        return Err("not a host block".into());
    };
    assert!(source.starts_with("report:drafted "), "{source}");
    assert!(block().is_none(), "one block for a kind");
    Ok(())
}

#[test]
fn a_panic_is_drafted_by_the_hook_without_its_message() -> TestResult {
    let (_dir, place) = place("panic")?;
    watch(place.clone());
    // A slice out of range panics with the text in its message.
    let private = "/srv/acme fix/secret-branch sk-000000";
    let caught = std::panic::catch_unwind(|| private[100..].len());
    assert!(caught.is_err());
    let dir = place.kb.join(".git/writfold/reports");
    let mut texts = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "json") {
            texts.push(std::fs::read_to_string(path)?);
        }
    }
    let [draft] = texts.as_slice() else {
        return Err(format!("not one draft: {texts:?}").into());
    };
    assert!(draft.contains("a panic at apps/writfold-agent/src/faults/tests.rs:"));
    for private in ["acme", "secret-branch", "sk-000000"] {
        assert!(!draft.contains(private), "{private}: {draft}");
    }
    Ok(())
}
