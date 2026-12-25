use super::*;
use writfold_runtime::testdir::Dir;

fn after(own: &PathBuf, ran: (&str, bool), written: &[PathBuf], printed: &str) -> String {
    let mut text = printed.to_owned();
    noted(std::slice::from_ref(own), ran, written, &mut text);
    text[printed.len()..].to_owned()
}

#[test]
fn a_command_that_meets_writfolds_folder_is_told_why() -> Result<(), String> {
    let dir = Dir::new("run-own").map_err(|why| why.to_string())?;
    let tree = std::fs::canonicalize(&dir).map_err(|why| why.to_string())?;
    let own = tree.join("dots/writfold");
    std::fs::create_dir_all(&own).map_err(|why| why.to_string())?;
    let written = std::slice::from_ref(&tree);
    let said = after(&own, ("ls ~/.config/writfold", false), written, "");
    assert_eq!(said, format!("\n{EMPTY}\n"));
    let busy = "mv: cannot move 'dots' to 'other': Device or resource busy";
    let said = after(&own, ("mv dots other", true), written, busy);
    let held = tree.join("dots");
    assert!(
        said.contains(&format!("note: {} holds", held.display())),
        "{said}"
    );
    assert!(said.contains("copy and remove instead"), "{said}");
    // Not said of a command that worked, nor where nothing is held.
    assert_eq!(after(&own, ("cat log", false), written, busy), "");
    assert_eq!(after(&own, ("mv a b", true), &[], busy), "");
    Ok(())
}
