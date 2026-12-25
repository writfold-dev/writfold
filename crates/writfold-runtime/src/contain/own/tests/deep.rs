//! What lies deep in a written folder, a repository the host keeps (#1337) or
//! Writfold's own folder (#1477), is held from the top.
use super::super::super::sandbox::{Folders, Spec, Tools, available, command_keeping};
use super::super::*;
use super::{CASES, TestResult, made, said};
use std::process::Command;

/// A repository the host keeps is held in place as Writfold's own folder is
/// (#1337), and a folder of Writfold's that is not there yet is made with
/// those above it, so that it can be (#1477). The arguments are looked at, so
/// this runs where there is no sandbox too.
#[test]
fn what_is_kept_deep_in_a_written_folder_is_held_from_the_top() -> TestResult {
    let dir = crate::testdir::Dir::new("contain-deep").map_err(said)?;
    let tree = std::fs::canonicalize(&dir).map_err(said)?.join("tree");
    let kept = tree.join("a/b/.git");
    std::fs::create_dir_all(&kept).map_err(said)?;
    let own = tree.join("x/y/z/writfold");
    let more = Folders {
        keep: vec![kept.clone()],
        ..Folders::default()
    };
    let argv = ["true".to_owned()];
    let spec = Spec {
        tree: &tree,
        kb: &tree,
        write: true,
        network: false,
        more: &more,
        outputs: &[],
        tools: &Tools::default(),
        cwd: &tree,
        env: &[],
        argv: &argv,
    };
    let made = command_keeping(&spec, std::slice::from_ref(&own));
    assert!(own.is_dir(), "not made");
    let args: Vec<PathBuf> = made.get_args().map(PathBuf::from).collect();
    let last = |flag: &str, at: &Path| {
        args.windows(3)
            .rposition(|three| three[0].to_string_lossy().starts_with(flag) && three[2] == at)
    };
    for held in ["a", "a/b", "x", "x/y", "x/y/z"] {
        let pin = last("--bind", &tree.join(held));
        assert!(pin.is_some(), "{held}: {args:?}");
        if held.starts_with('a') {
            assert!(pin < last("--ro-bind", &kept), "{held}: {args:?}");
        }
    }
    Ok(())
}

/// The same in a real sandbox: nothing is put at either path.
#[test]
fn a_contained_command_cannot_put_anything_at_a_deep_place() -> TestResult {
    if !available() {
        return Ok(());
    }
    let mut made = made(&CASES[4])?;
    made.own = made.holder.join("x/y/writfold");
    let kept = made.holder.join("a/b/.git");
    std::fs::create_dir_all(&kept).map_err(said)?;
    made.folders.keep = vec![kept.clone()];
    let holder = made.holder.display();
    let script = format!(
        "cd {holder}; for at in x x/y a a/b a/b/.git; do mv $at other 2>/dev/null && echo moved $at; done; \
         echo x > x/y/writfold/harness.toml; echo x > a/b/.git/config; echo done"
    );
    assert_eq!(made.printed(&script)?, "done\n");
    assert!(made.own.is_dir() && !made.own.join("harness.toml").exists());
    assert!(!kept.join("config").exists());
    Ok(())
}

/// Past the shell's limit of open files the message names that limit.
#[test]
fn past_the_limit_of_open_files_the_refusal_names_it() -> TestResult {
    if !available() || !crate::contain::sandbox::by_descriptor() {
        return Ok(());
    }
    let mut made = made(&CASES[4])?;
    for n in 0..30 {
        let kept = made.holder.join(format!("r{n}/.git"));
        std::fs::create_dir_all(&kept).map_err(said)?;
        made.folders.keep.push(kept);
    }
    let inner = made.command("true");
    let out = Command::new("bash")
        .args(["-p", "-c", "ulimit -n 24; exec \"$0\" \"$@\""])
        .arg(inner.get_program())
        .args(inner.get_args())
        .output()
        .map_err(said)?;
    let why = String::from_utf8_lossy(&out.stderr);
    assert!(why.contains("the limit of open files here is 24"), "{why}");
    Ok(())
}
