use super::*;
use writfold_runtime::testdir::Dir;

fn after(own: &PathBuf, failed: bool, written: &[PathBuf], printed: &str) -> String {
    let mut text = printed.to_owned();
    noted(std::slice::from_ref(own), failed, written, &mut text);
    text[printed.len()..].to_owned()
}

#[test]
fn a_command_that_fails_on_writfolds_folder_is_told_why() -> Result<(), String> {
    let dir = Dir::new("run-own").map_err(|why| why.to_string())?;
    let tree = std::fs::canonicalize(&dir).map_err(|why| why.to_string())?;
    let own = tree.join("dots/writfold");
    std::fs::create_dir_all(&own).map_err(|why| why.to_string())?;
    let written = std::slice::from_ref(&tree);
    let missing = "cat: /home/a/.config/writfold/harness.toml: No such file or directory";
    assert_eq!(after(&own, true, written, missing), format!("\n{EMPTY}\n"));
    let busy = "mv: cannot move 'dots' to 'other': Device or resource busy";
    let said = after(&own, true, written, busy);
    let held = tree.join("dots");
    assert!(
        said.contains(&format!("note: {} holds", held.display())),
        "{said}"
    );
    assert!(said.contains("copy and remove instead"), "{said}");
    // Never of a command that worked, nor where nothing is held or named.
    assert_eq!(after(&own, false, written, missing), "");
    assert_eq!(after(&own, false, written, busy), "");
    assert_eq!(after(&own, true, &[], busy), "");
    assert_eq!(after(&own, true, written, "no such file"), "");
    Ok(())
}
