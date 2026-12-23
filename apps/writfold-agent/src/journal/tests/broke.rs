use super::*;

/// A write that fails is told once, with the place in this source (#891),
/// and the journal stays broken as before.
#[test]
fn a_failed_write_says_where_once() -> TestResult {
    let (_dir, at) = scratch("broke")?;
    std::fs::write(&at, "").map_err(|e| e.to_string())?;
    let file = std::fs::File::open(&at).map_err(|e| e.to_string())?;
    let mut journal = FileJournal::over(file);
    assert!(journal.broke().is_none());
    assert!(journal.applied(&loaded()).is_err());
    let place = journal.broke().ok_or("nothing told")?;
    assert_eq!(place.file(), "apps/writfold-agent/src/journal.rs");
    assert!(journal.broke().is_none());
    assert!(journal.applied(&loaded()).is_err(), "still broken");
    assert!(journal.broke().is_none(), "told once");
    Ok(())
}
