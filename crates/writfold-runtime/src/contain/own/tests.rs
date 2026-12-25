use super::super::sandbox::{Folders, Spec, Tools, available, command_keeping};
use std::path::{Path, PathBuf};

type TestResult = Result<(), String>;

/// What a sandbox binds beside its tree, and whether the tree is writable.
#[derive(Default)]
struct Shown {
    tree_written: bool,
    folders: Folders,
}

/// What `script` prints in a sandbox of `shown`, keeping `own`.
fn printed(root: &Path, shown: &Shown, own: &Path, script: &str) -> Result<String, String> {
    let tree = root.join("tree");
    let argv = ["sh".to_owned(), "-c".to_owned(), script.to_owned()];
    let spec = Spec {
        tree: &tree,
        kb: &tree,
        write: shown.tree_written,
        network: false,
        more: &shown.folders,
        outputs: &[],
        tools: &Tools::default(),
        cwd: &tree,
        env: &[],
        argv: &argv,
    };
    let out = command_keeping(&spec, &[own.to_owned()])
        .output()
        .map_err(|why| why.to_string())?;
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// [`printed`] with `folders` to write, keeping `config/writfold`.
fn ran(root: &Path, folders: &[PathBuf], script: &str) -> Result<String, String> {
    let shown = Shown {
        folders: Folders {
            write: folders.to_vec(),
            ..Folders::default()
        },
        ..Shown::default()
    };
    printed(root, &shown, &root.join("config/writfold"), script)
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

/// A dotfiles repository that `~/.config` links into: Writfold's folder lies
/// two folders below what the command may write.
#[test]
fn a_folder_above_writfolds_own_cannot_be_renamed() -> TestResult {
    if !available() {
        return Ok(());
    }
    let said = |why: std::io::Error| why.to_string();
    let dir = crate::testdir::Dir::new("contain-deep").map_err(said)?;
    let root = std::fs::canonicalize(&dir).map_err(said)?;
    for (name, work) in [("tree", false), ("work", true)] {
        let holder = root.join(name);
        let own = holder.join("dots/config/writfold");
        std::fs::create_dir_all(&own).map_err(said)?;
        std::fs::create_dir_all(root.join("tree")).map_err(said)?;
        std::fs::write(own.join("harness.toml"), "kept").map_err(said)?;
        let shown = Shown {
            tree_written: true,
            folders: Folders {
                work: if work {
                    vec![holder.clone()]
                } else {
                    Vec::new()
                },
                ..Folders::default()
            },
        };
        let script = format!(
            "cd {}; mv dots/config dots/other && echo moved; mv dots other && echo moved; \
             echo x > dots/config/writfold/harness.toml && echo wrote; \
             echo ok > dots/config/beside && echo ok > dots/beside && echo ok > beside && echo beside",
            holder.display()
        );
        assert_eq!(printed(&root, &shown, &own, &script)?, "beside\n", "{name}");
        let kept = std::fs::read_to_string(own.join("harness.toml")).map_err(said)?;
        assert_eq!(kept, "kept", "{name}");
    }
    Ok(())
}

#[test]
fn the_files_beside_the_stored_sign_in_read_as_empty() -> TestResult {
    if !available() {
        return Ok(());
    }
    let said = |why: std::io::Error| why.to_string();
    let dir = crate::testdir::Dir::new("contain-beside").map_err(said)?;
    let root = std::fs::canonicalize(&dir).map_err(said)?;
    let own = root.join("config/writfold");
    for folder in [&root.join("tree"), &own] {
        std::fs::create_dir_all(folder).map_err(said)?;
    }
    for name in ["auth.json", "auth.json.bak", ".auth.json.1.tmp"] {
        std::fs::write(own.join(name), "token").map_err(said)?;
    }
    std::fs::write(own.join("harness.toml"), "kept").map_err(said)?;
    let c = own.display();
    let script = format!("cd {c}; cat auth.json auth.json.bak .auth.json.1.tmp harness.toml");
    for write in [false, true] {
        let folder = vec![root.join("config")];
        let (read, write_to) = if write {
            (Vec::new(), folder)
        } else {
            (folder, Vec::new())
        };
        let shown = Shown {
            folders: Folders {
                read,
                write: write_to,
                ..Folders::default()
            },
            ..Shown::default()
        };
        assert_eq!(
            printed(&root, &shown, &own, &script)?,
            "kept",
            "write: {write}"
        );
    }
    Ok(())
}
