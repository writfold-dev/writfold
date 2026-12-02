//! `vocab check --since REV` (#288): the verdict word and the exit status
//! agree. An off-table change is a misfit, a change that cannot be judged
//! and history that is not local are untyped, and a change on the record
//! written without `--by` carries no `by`.
mod support;

use support::vocab::{LIFE, put, put_asset, put_kind};
use support::{TestResult, World, git, world};
use writfold_kb::Verb;
use writfold_kb::write::Write;
use writfold_kb::write::status::SetStatus;

const LIFE_PATH: &str = ".writfold/vocabulary/lifecycles/svc.toml";

fn declared() -> TestResult<World> {
    let w = world(&[])?;
    put(&w, LIFE_PATH, LIFE)?;
    put_kind(&w, "service", "lifecycle = \"svc\"\n")?;
    // Only the records each test writes: the fixture's others misfit here.
    for dir in ["inventory/assets", "inventory/relationships"] {
        for entry in std::fs::read_dir(w.kb.join(dir))? {
            std::fs::remove_file(entry?.path())?;
        }
    }
    Ok(w)
}

fn head(w: &World) -> TestResult<String> {
    Ok(git(&w.kb, &["rev-parse", "HEAD"])?.trim().to_owned())
}

fn since(w: &World, rev: &str) -> TestResult<(String, u8)> {
    w.run(&w.request(Verb::VocabSince { since: rev.into() }))
}

fn edit(w: &World, id: &str, from: &str, to: &str) -> TestResult {
    let path = w.kb.join(format!("inventory/assets/{id}.json"));
    let text = std::fs::read_to_string(&path)?.replace(from, to);
    Ok(std::fs::write(path, text)?)
}

#[test]
fn an_off_table_change_makes_the_word_misfit_not_conforms() -> TestResult {
    let w = declared()?;
    put_asset(&w, "svc-a", "service", "active")?;
    let rev = head(&w)?;
    let (text, exit) = since(&w, &rev)?;
    assert_eq!(exit, 0, "{text}");
    assert!(
        text.contains("vocabulary=conforms") && text.contains("off-table=0"),
        "{text}"
    );
    // Every record fits now; the change it took to get there did not.
    edit(&w, "svc-a", "active", "planned")?;
    let (text, exit) = since(&w, &rev)?;
    assert_eq!(exit, 2, "{text}");
    assert!(
        text.contains("vocabulary=misfit") && text.contains("off-table=1"),
        "{text}"
    );
    assert!(!text.contains("vocabulary=conforms"), "{text}");
    Ok(())
}

#[test]
fn history_that_is_not_local_makes_the_word_unknown() -> TestResult {
    let w = declared()?;
    put_asset(&w, "svc-a", "service", "active")?;
    let (text, exit) = since(&w, "0123456789abcdef0123456789abcdef01234567")?;
    assert_eq!(exit, 2, "{text}");
    assert!(
        text.contains("vocabulary=unknown") && text.contains("history-not-local"),
        "{text}"
    );
    Ok(())
}

#[test]
fn a_change_whose_lifecycle_does_not_read_is_untyped_not_skipped() -> TestResult {
    let w = declared()?;
    put_asset(&w, "svc-a", "service", "active")?;
    let rev = head(&w)?;
    edit(&w, "svc-a", "active", "planned")?;
    put(
        &w,
        LIFE_PATH,
        "schema = \"writfold-lifecycle/1\"\nstates = [\n",
    )?;
    let (text, exit) = since(&w, &rev)?;
    assert_ne!(exit, 0, "{text}");
    assert!(!text.contains("vocabulary=conforms"), "{text}");
    assert!(
        !text.contains("vocabulary=misfit"),
        "an unread table condemned\n{text}"
    );
    Ok(())
}

#[test]
fn a_change_on_the_record_without_by_writes_no_by() -> TestResult {
    let w = declared()?;
    put_asset(&w, "svc-c", "service", "active")?;
    let write = Write::SetStatus(SetStatus {
        target: "svc-c".into(),
        state: "retired".into(),
        note: Some("done".into()),
        ..SetStatus::default()
    });
    let (text, exit) = w.run(&w.request(Verb::Write(write)))?;
    assert_eq!(exit, 0, "{text}");
    let file = std::fs::read_to_string(w.kb.join("inventory/assets/svc-c.json"))?;
    assert!(
        file.contains("\"writfold_change\"") && file.contains("\"note\": \"done\""),
        "{file}"
    );
    assert!(!file.contains("\"by\""), "{file}");
    Ok(())
}
