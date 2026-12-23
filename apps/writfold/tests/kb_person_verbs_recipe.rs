//! The person-only ways past a guard (#249) as published in
//! `docs/guide/recipes/person-verbs.sh` and `claude-permissions.sh`: the
//! guard rules make a matched call ask (or deny) and let the agent's own
//! ways through; the permissions block names each person-only command and
//! edited path once.
mod own_home;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

struct Setup {
    dir: PathBuf,
    bin: PathBuf,
}

impl Drop for Setup {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
        let _ = std::fs::remove_dir_all(&self.bin);
    }
}

fn setup(name: &str) -> Result<Setup> {
    let dir = std::env::temp_dir().join(format!("writfold-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("inventory/assets"))?;
    // `paths` look for the nearest `.git` above the file; nothing is run.
    std::fs::create_dir_all(dir.join(".git"))?;
    let bin = dir.with_extension("bin");
    let _ = std::fs::remove_dir_all(&bin);
    std::fs::create_dir_all(&bin)?;
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_writfold"), bin.join("writfold"))?;
    Ok(Setup { dir, bin })
}

fn command(s: &Setup, program: &str) -> Command {
    let mut c = crate::own_home::command(program);
    c.env(
        "PATH",
        format!(
            "{}:{}",
            s.bin.display(),
            std::env::var("PATH").unwrap_or_default()
        ),
    )
    .env("GIT_CONFIG_GLOBAL", "/dev/null")
    .env_remove("WRITFOLD_KB")
    .env_remove("WRITFOLD_SESSION");
    c
}

fn recipe(s: &Setup, script: &str, args: &[&str]) -> Result<Output> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut c = command(s, "sh");
    c.arg(root.join("docs/guide/recipes").join(script))
        .args(args);
    Ok(c.output()?)
}

fn text(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr)
}

/// Write each `# file:` section of the recipe's output under the KB.
fn install(s: &Setup, printed: &str) -> Result<usize> {
    let mut n = 0;
    for section in printed.split("# file: ").skip(1) {
        let (path, body) = section.split_once('\n').ok_or("no body")?;
        let at = s.dir.join(path);
        std::fs::create_dir_all(at.parent().ok_or("parent")?)?;
        std::fs::write(at, body)?;
        n += 1;
    }
    Ok(n)
}

fn check(s: &Setup, kind: &str, flag: &str, subject: &str) -> Result<(u8, String)> {
    let mut c = command(s, "writfold");
    c.args(["kb", "guard", "check", "--kb"])
        .arg(&s.dir)
        .args(["--kind", kind, flag, subject, "--tool", "Edit", "--cwd"])
        .arg(&s.dir);
    let out = c.output()?;
    Ok((out.status.code().map_or(255, |c| c as u8), text(&out)))
}

#[test]
fn person_verbs_ask_and_leave_the_agents_ways() -> Result {
    let s = setup("person-verbs")?;
    let kb = s.dir.to_string_lossy().into_owned();
    let out = recipe(&s, "person-verbs.sh", &["ask", &kb])?;
    assert!(out.status.success(), "{}", text(&out));
    let printed = String::from_utf8_lossy(&out.stdout).into_owned();
    assert_eq!(install(&s, &printed)?, 12, "{printed}");
    let lint = command(&s, "writfold")
        .args(["kb", "lint", "--kb"])
        .arg(&s.dir)
        .output()?;
    assert!(!text(&lint).contains("guard-rule"), "{}", text(&lint));
    for asked in [
        "writfold kb gate waive unit --reason r --by me",
        "writfold kb gate attest review --statement s --by me",
        "writfold kb gate set-aside a.json --reason r --by me",
        "writfold kb plan skip --reason r --by me",
        "writfold kb plan repin --reason r --by me",
        "writfold kb plan repin --step a#1/b --premise T --revision abc12345 --reason r --by me",
        "writfold kb deliver waive --check c --reason r --by me",
        "writfold kb deliver withdraw --reason r --by me",
        "writfold kb status run-1 --set closed --incomplete --note n",
        "writfold kb guard record --kind shell --session s",
    ] {
        let (exit, said) = check(&s, "shell", "--command", asked)?;
        assert_eq!(exit, 2, "{asked}: {said}");
    }
    for edited in [
        ".writfold/guards/commit.toml",
        ".writfold/gates/unit.toml",
        ".writfold/runs.toml",
    ] {
        let (exit, said) = check(&s, "file.write", "--path", edited)?;
        assert_eq!(exit, 2, "{edited}: {said}");
    }
    for allowed in [
        "writfold kb gate run unit",
        "writfold kb plan advance",
        "git commit -m x",
    ] {
        let (exit, said) = check(&s, "shell", "--command", allowed)?;
        assert_eq!(exit, 0, "{allowed}: {said}");
    }
    Ok(())
}

#[test]
fn deny_makes_the_same_calls_refused() -> Result {
    let s = setup("person-verbs-deny")?;
    let kb = s.dir.to_string_lossy().into_owned();
    let out = recipe(&s, "person-verbs.sh", &["deny", &kb])?;
    assert!(out.status.success(), "{}", text(&out));
    install(&s, &String::from_utf8_lossy(&out.stdout))?;
    let (exit, said) = check(
        &s,
        "shell",
        "--command",
        "writfold kb gate waive u --reason r --by m",
    )?;
    assert_eq!(exit, 3, "{said}");
    let refused = recipe(&s, "person-verbs.sh", &["maybe", &kb])?;
    assert_eq!(refused.status.code(), Some(2));
    Ok(())
}

#[test]
fn the_permissions_block_names_each_person_only_way_once() -> Result {
    let s = setup("claude-permissions")?;
    let kb = s.dir.to_string_lossy().into_owned();
    let out = recipe(&s, "claude-permissions.sh", &[&kb])?;
    assert!(out.status.success(), "{}", text(&out));
    let value: serde_json::Value = serde_json::from_slice(&out.stdout)?;
    let ask: Vec<&str> = value["permissions"]["ask"]
        .as_array()
        .ok_or("ask")?
        .iter()
        .filter_map(|v| v.as_str())
        .collect();
    for want in [
        "Bash(writfold kb gate waive:*)",
        "Bash(writfold kb gate attest:*)",
        "Bash(writfold kb gate set-aside:*)",
        "Bash(writfold kb plan skip:*)",
        "Bash(writfold kb plan repin:*)",
        "Bash(writfold kb deliver waive:*)",
        "Bash(writfold kb deliver withdraw:*)",
        "Bash(writfold kb status:*)",
        "Bash(writfold kb guard record:*)",
        "Edit(**/.writfold/guards/**)",
        "Edit(**/.writfold/gates/**)",
        "Edit(**/.writfold/runs.toml)",
    ] {
        assert_eq!(ask.iter().filter(|a| **a == want).count(), 1, "{want}");
    }
    assert_eq!(ask.len(), 12, "{ask:?}");
    assert!(
        !ask.iter()
            .any(|a| a.contains("gate run") || a.contains("advance"))
    );
    // An agent checkpoints as a matter of course; the way that names the
    // verb is a person starting a new session, which is no command.
    assert!(!ask.iter().any(|a| a.contains("checkpoint")), "{ask:?}");
    Ok(())
}
