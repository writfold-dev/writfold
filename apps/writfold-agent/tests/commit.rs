//! The `commit` tool through a whole session with the fake provider (#853):
//! the box's standing, the site a guard rule for `git commit` judges, and
//! the harness files.
mod fake;

use fake::{calls, done, serve};
use std::path::Path;
use writfold_runtime::testdir::{Dir, command};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn put(path: &Path, text: &str) -> TestResult {
    std::fs::create_dir_all(path.parent().ok_or("no parent")?)?;
    std::fs::write(path, text)?;
    Ok(())
}

fn git(dir: &Path, args: &[&str]) -> TestResult<String> {
    let done = command("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.email=t@example.invalid", "-c", "user.name=t"])
        .args(args)
        .output()?;
    if !done.status.success() {
        return Err(format!("git {args:?} failed").into());
    }
    Ok(String::from_utf8_lossy(&done.stdout).trim_end().to_owned())
}

/// A repository with a change and a hook, and an operator's home beside it.
struct World {
    dir: Dir,
}

impl World {
    fn new(name: &str) -> TestResult<World> {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = Dir::new(&format!("commit-{name}"))?;
        std::fs::create_dir_all(dir.join("tmp"))?;
        put(&dir.join("kb/a"), "one\n")?;
        let world = World { dir };
        let kb = world.dir.join("kb");
        git(&kb, &["init", "-q", "-b", "main"])?;
        std::fs::create_dir_all(kb.join("inventory/assets"))?;
        git(&kb, &["add", "a"])?;
        git(&kb, &["commit", "-q", "-m", "fixture"])?;
        put(&kb.join("a"), "two\n")?;
        let hook = kb.join(".git/hooks/pre-commit");
        let marker = world.dir.join("marker");
        put(
            &hook,
            &format!("#!/bin/sh\necho ran > '{}'\n", marker.display()),
        )?;
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755))?;
        world.home(
            ".gitconfig",
            "[user]\nname = Op\nemail = op@example.invalid\n",
        )?;
        Ok(world)
    }

    fn home(&self, name: &str, text: &str) -> TestResult {
        put(&self.dir.join("home").join(name), text)
    }

    /// One session in which the model calls `commit` once, then says Done.
    fn session(&self) -> TestResult<String> {
        let kb = self.dir.join("kb");
        let arguments = serde_json::json!({"message": "Say two", "paths": ["a"]});
        let (base, seen) = serve(vec![calls("commit", &arguments.to_string()), done()])?;
        let out = command(env!("CARGO_BIN_EXE_writfold-agent"))
            .env("TMPDIR", self.dir.join("tmp"))
            .env("HOME", self.dir.join("home"))
            .env("XDG_CONFIG_HOME", "/nonexistent/writfold-test-config")
            .env("XDG_STATE_HOME", self.dir.join("state"))
            .env("OPENAI_BASE_URL", base)
            .env("OPENAI_API_KEY", "test-key")
            .current_dir(&kb)
            .arg("--kb")
            .arg(&kb)
            .args(["--session", "s-commit", "--model", "openai"])
            .args(["--prompt", "Commit it."])
            .output()?;
        let sent = seen.lock().map(|all| all.join("\n")).unwrap_or_default();
        Ok(String::from_utf8_lossy(&out.stdout).into_owned()
            + &String::from_utf8_lossy(&out.stderr)
            + &sent)
    }

    fn subject(&self) -> TestResult<String> {
        git(&self.dir.join("kb"), &["log", "-1", "--format=%s %an"])
    }
}

const HELD: &str = "schema = \"writfold-harness/1\"\n[effects]\ncommit = \"held\"\n";
const OPERATORS: &str = ".config/writfold/harness.toml";

#[test]
fn a_commit_the_operator_holds_is_made_as_them_with_no_hook() -> TestResult {
    let world = World::new("held")?;
    world.home(OPERATORS, HELD)?;
    let text = world.session()?;
    assert_eq!(world.subject()?, "Say two Op", "{text}");
    assert!(!world.dir.join("marker").exists(), "{text}");
    assert!(text.contains("⎿ hooks not run: pre-commit"), "{text}");
    assert!(text.contains("1 file · +1 -1 · a"), "{text}");
    Ok(())
}

#[test]
fn a_commit_asks_and_with_no_operator_nothing_is_committed() -> TestResult {
    let world = World::new("asks")?;
    let text = world.session()?;
    assert_eq!(world.subject()?, "fixture t", "{text}");
    assert!(text.contains("there is no operator"), "{text}");
    Ok(())
}

#[test]
fn a_guard_rule_for_git_commit_judges_the_tool() -> TestResult {
    let world = World::new("rule")?;
    world.home(OPERATORS, HELD)?;
    put(
        &world.dir.join("kb/.writfold/guards/commit.toml"),
        "schema = \"writfold-guard-rule/1\"\nid = \"commit\"\nevent = \"pre-tool-use\"\ncommands = [\"git commit\"]\nrequire = [\"never\"]\naction = \"deny\"\n",
    )?;
    let text = world.session()?;
    assert_eq!(world.subject()?, "fixture t", "{text}");
    assert!(text.contains("refused at publish by rule commit"), "{text}");
    Ok(())
}

#[test]
fn a_project_file_cannot_hold_commits() -> TestResult {
    let world = World::new("project")?;
    put(&world.dir.join("kb/.writfold/harness.toml"), HELD)?;
    let text = world.session()?;
    assert!(
        text.contains("line 3") && text.contains("`commit = \"held\"` is refused"),
        "{text}"
    );
    assert_eq!(world.subject()?, "fixture t", "{text}");
    Ok(())
}
