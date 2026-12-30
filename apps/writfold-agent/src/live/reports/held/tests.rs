use super::*;

/// The window between the session's own check of the files and the read of
/// the rules it posts by: a list broken in it gives no rules, never an empty
/// list.
#[test]
fn a_list_broken_after_the_start_check_gives_no_rules() -> Result<(), Box<dyn std::error::Error>> {
    let dir = writfold_runtime::testdir::Dir::new("rules-broken")?;
    let folder = dir.join(".config/writfold");
    std::fs::create_dir_all(&folder)?;
    let file = "schema = \"writfold-harness/1\"\n[hold]\nscopes = [\"report\"]\n[reports]\ndeny = \"report-deny.toml\"\n";
    std::fs::write(folder.join("harness.toml"), file)?;
    let list = folder.join("report-deny.toml");
    let good =
        "schema = \"writfold-deny/1\"\naudience = \"report\"\nrules = [\"codename: bluefin\"]\n";
    std::fs::write(&list, good)?;
    let checked = standings::for_session(&[], Some(&dir))?;
    let rules = Rules::read(checked.report, Some(&dir))?;
    assert_eq!(rules.said.deny.rules.len(), 1);
    for broken in [Some("not a list"), None] {
        match broken {
            Some(text) => std::fs::write(&list, text)?,
            None => std::fs::remove_file(&list)?,
        }
        let read = Rules::read(checked.report, Some(&dir));
        assert!(read.is_err(), "{broken:?}: {read:?}");
    }
    // What was read before stays what it was.
    assert_eq!(rules.said.deny.rules.len(), 1);
    Ok(())
}
