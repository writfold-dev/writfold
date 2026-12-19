//! The Git hook recipe of `docs/guide/recipes/` (#722) runs as published:
//! a commit and a push written three ways (plain, inside `sh -c` with a
//! variable, from a script) get the same refusal, because Git runs its
//! hook however the command was typed.
use std::path::Path;
use std::process::Command;

#[path = "scratch/mod.rs"]
mod scratch;
use scratch::Dir;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

#[test]
fn a_push_is_refused_the_same_whichever_way_it_is_written() -> Result {
    let scratch = Dir::new("githooks")?;
    let dir = scratch.join("run");
    let bin = scratch.join("bin");
    std::fs::create_dir_all(&bin)?;
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_writfold"), bin.join("writfold"))?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = Command::new("sh")
        .arg(root.join("docs/guide/recipes/git-hooks-rehearsal.sh"))
        .arg(&dir)
        .env(
            "PATH",
            format!(
                "{}:{}",
                bin.display(),
                std::env::var("PATH").unwrap_or_default()
            ),
        )
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env_remove("WRITFOLD_KB")
        .env_remove("WRITFOLD_SESSION")
        .output()?;
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{text}");
    let section = |title: &str| -> String {
        text.split("\n## ")
            .find(|s| s.starts_with(title))
            .unwrap_or_default()
            .to_owned()
    };
    let commit = section("commit");
    assert!(
        commit.contains("git commit owes: no current KB run"),
        "{commit}"
    );
    assert!(commit.contains("commit-msg: refused"), "{commit}");
    for title in [
        "push, plain",
        "push, in sh -c with a variable",
        "push, from a script",
    ] {
        let case = section(title);
        assert!(
            case.contains("git push origin owes: no current KB run"),
            "{case}"
        );
        assert!(case.contains("pre-push: refused"), "{case}");
        assert!(case.contains("# exit=1"), "{case}");
    }
    Ok(())
}
