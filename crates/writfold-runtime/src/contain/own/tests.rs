use super::super::sandbox::{Folders, Spec, Tools, available, command_keeping};
use std::path::{Path, PathBuf};

type TestResult = Result<(), String>;

/// What `script` prints in a sandbox that may write `folders`, keeping
/// `config/writfold` of its own.
fn ran(root: &Path, folders: &[PathBuf], script: &str) -> Result<String, String> {
    let more = Folders {
        write: folders.to_vec(),
        ..Folders::default()
    };
    let tree = root.join("tree");
    let argv = ["sh".to_owned(), "-c".to_owned(), script.to_owned()];
    let spec = Spec {
        tree: &tree,
        kb: &tree,
        write: false,
        network: false,
        more: &more,
        outputs: &[],
        tools: &Tools::default(),
        cwd: &tree,
        env: &[],
        argv: &argv,
    };
    let out = command_keeping(&spec, &[root.join("config/writfold")])
        .output()
        .map_err(|why| why.to_string())?;
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[test]
fn a_command_that_may_write_the_folder_above_cannot_change_writfolds_own() -> TestResult {
    if !available() {
        return Ok(());
    }
    let said = |why: std::io::Error| why.to_string();
    let dir = crate::testdir::Dir::new("contain-own").map_err(said)?;
    let root = std::fs::canonicalize(&dir).map_err(said)?;
    let config = root.join("config");
    for folder in [root.join("tree"), config.join("writfold")] {
        std::fs::create_dir_all(folder).map_err(said)?;
    }
    std::fs::write(config.join("writfold/auth.json"), "token").map_err(said)?;
    std::fs::write(config.join("writfold/harness.toml"), "kept").map_err(said)?;
    let c = config.display();
    let script = format!(
        "cd {c}; echo x > writfold/harness.toml && echo wrote; mv writfold other && echo moved; \
         rm -rf writfold && echo removed; cat writfold/auth.json; cat writfold/harness.toml; \
         echo ok > beside && echo beside"
    );
    let text = ran(&root, std::slice::from_ref(&config), &script)?;
    assert_eq!(text, "keptbeside\n");
    let kept = std::fs::read_to_string(config.join("writfold/harness.toml")).map_err(said)?;
    assert_eq!(kept, "kept");
    // One that is not there yet is made before the command, and kept empty.
    std::fs::remove_dir_all(config.join("writfold")).map_err(said)?;
    let script = format!("echo x > {c}/writfold/harness.toml && echo wrote; echo done");
    assert_eq!(
        ran(&root, std::slice::from_ref(&config), &script)?,
        "done\n"
    );
    assert!(!config.join("writfold/harness.toml").exists());
    Ok(())
}
