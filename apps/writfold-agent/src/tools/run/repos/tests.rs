//! What a look through a work folder finds.
use super::*;
use writfold_runtime::testdir::Dir;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn every_repository_below_is_kept_and_counted() -> TestResult {
    let dir = Dir::new("repos")?;
    let init = |at: &str, bare: bool| -> TestResult {
        let mut git = std::process::Command::new("git");
        git.args(["init", "-q"]);
        if bare {
            git.arg("--bare");
        }
        let done = git.arg(dir.join(at)).output()?;
        done.status.success().then_some(()).ok_or("git init".into())
    };
    init("folder", false)?;
    init("folder/one", false)?;
    init("folder/deep/er/two", false)?;
    init("folder/bare.git", true)?;
    init("folder/target/checkout", false)?;
    std::fs::write(dir.join("folder/.gitignore"), "target/\n")?;
    std::fs::create_dir_all(dir.join("folder/one/.writfold"))?;
    std::fs::create_dir_all(dir.join("folder/linked"))?;
    std::fs::write(dir.join("folder/linked/.git"), "gitdir: ../x\n")?;
    let folder = std::fs::canonicalize(dir.join("folder"))?;
    let found = repositories(&folder, &folder);
    for kept in [
        ".git",
        "one/.git",
        "one/.writfold",
        "deep/er/two/.git",
        "bare.git",
        "target/checkout/.git",
        "linked/.git",
    ] {
        assert!(found.keep.contains(&folder.join(kept)), "{kept}: {found:?}");
    }
    assert_eq!(found.count, 5, "{found:?}");
    assert!(!found.cut, "{found:?}");
    Ok(())
}

#[test]
fn a_look_that_reached_its_bound_says_so() {
    let mut held = Inventory::default();
    held.why = Some(Why::Limit {
        limit: LIMIT,
        folder: PathBuf::new(),
        under: 0,
    });
    assert!(of(Path::new("/nonexistent"), &held).cut);
}
