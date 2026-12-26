//! The host's commit against real repositories in a scratch folder, with a
//! home of their own.
use super::*;
use std::path::Path;
use writfold_core::native::commit::Place;
use writfold_harness::id::CallId;
use writfold_runtime::testdir::Dir;

type TestResult = Result<(), Box<dyn std::error::Error>>;

struct Fixture {
    home: Dir,
    repo: Dir,
}

impl Fixture {
    fn new(name: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let fixture = Fixture {
            home: Dir::new(&format!("{name}-home"))?,
            repo: Dir::new(&format!("{name}-repo"))?,
        };
        fixture.write_home(
            ".gitconfig",
            "[user]\nname = Op\nemail = op@example.invalid\n",
        )?;
        fixture.git(&["init", "-q", "-b", "main"])?;
        for name in ["a", "b", "c"] {
            fixture.write(name, "one\n")?;
        }
        fixture.git(&["add", "a", "b", "c"])?;
        fixture.git(&["commit", "-q", "-m", "first"])?;
        Ok(fixture)
    }

    fn root(&self) -> PathBuf {
        std::fs::canonicalize(&self.repo).unwrap_or_else(|_| self.repo.to_path_buf())
    }

    fn env(&self) -> Vec<(OsString, OsString)> {
        vec![
            ("PATH".into(), std::env::var_os("PATH").unwrap_or_default()),
            ("HOME".into(), self.home.to_path_buf().into()),
            ("GIT_CONFIG_NOSYSTEM".into(), "1".into()),
        ]
    }

    /// Git as the operator types it in the fixture, hooks and all.
    fn git_at(&self, at: &Path, args: &[&str]) -> Result<String, Box<dyn std::error::Error>> {
        let done = std::process::Command::new("git")
            .args(args)
            .current_dir(at)
            .env_clear()
            .envs(self.env())
            .output()?;
        if !done.status.success() {
            return Err(String::from_utf8_lossy(&done.stderr).into_owned().into());
        }
        Ok(String::from_utf8_lossy(&done.stdout).trim_end().to_owned())
    }

    fn git(&self, args: &[&str]) -> Result<String, Box<dyn std::error::Error>> {
        self.git_at(&self.root(), args)
    }

    fn write(&self, name: &str, text: &str) -> std::io::Result<()> {
        let file = self.repo.join(name);
        std::fs::create_dir_all(file.parent().unwrap_or(&self.repo))?;
        std::fs::write(file, text)
    }

    fn write_home(&self, name: &str, text: &str) -> std::io::Result<()> {
        std::fs::write(self.home.join(name), text)
    }

    fn script(&self, at: &Path, marker: &Path) -> std::io::Result<()> {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::create_dir_all(at.parent().unwrap_or(Path::new("/")))?;
        std::fs::write(
            at,
            format!("#!/bin/sh\necho ran >> '{}'\ncat\n", marker.display()),
        )?;
        std::fs::set_permissions(at, std::fs::Permissions::from_mode(0o755))
    }

    fn tool(&self, tree: PathBuf) -> Commit {
        Commit::with_env(
            tree.clone(),
            tree,
            crate::trees::Trees::default(),
            self.env(),
        )
    }
}

fn call(tool: &Commit, message: &str, paths: &[&str], branch: Option<&str>) -> Call {
    let args = serde_json::json!({"message": message, "paths": paths, "branch": branch});
    let args = args.to_string();
    Call {
        net: false,
        shows: Vec::new(),
        commit: tool.planned(AgentId::MAIN, &args).map(Box::new),
        id: CallId(1),
        agent: AgentId::MAIN,
        tool: "commit".into(),
        kind: Kind::Commit,
        subject: message.to_owned(),
        args,
    }
}

fn ran(tool: &Commit, call: &Call) -> Outcome {
    crate::tools::done(tool, call)
}

fn plan_of(call: &Call) -> Result<&PlannedCommit, &'static str> {
    call.commit.as_deref().ok_or("not planned")
}

#[test]
fn a_commit_holds_exactly_the_named_paths_and_leaves_what_was_staged() -> TestResult {
    let fixture = Fixture::new("commit-two")?;
    for name in ["a", "b", "c"] {
        fixture.write(name, "one\ntwo\n")?;
    }
    fixture.write("new/d", "d\n")?;
    fixture.git(&["add", "c"])?;
    let tool = fixture.tool(fixture.root());
    let call = call(&tool, "Say two\n\n# kept as written", &["a", "new"], None);
    let plan = plan_of(&call)?;
    assert_eq!(plan.barred, None);
    assert_eq!(plan.branch.as_deref(), Some("main"));
    let shown = [
        ("a".to_owned(), "+1 -0".to_owned()),
        ("new/d".to_owned(), "+1 -0".to_owned()),
    ];
    assert_eq!(plan.files, shown);
    let out = ran(&tool, &call);
    assert_eq!(out.status, Status::Ok, "{}", out.text);
    assert_eq!(out.receipt.coverage, Coverage::Whole, "{}", out.text);
    let message = fixture.git(&["log", "-1", "--format=%B"])?;
    assert_eq!(message, "Say two\n\n# kept as written");
    let held = fixture.git(&["show", "--name-only", "--format=", "HEAD"])?;
    assert_eq!(held, "a\nnew/d");
    assert_eq!(fixture.git(&["diff", "--cached", "--name-only"])?, "c");
    assert_eq!(fixture.git(&["diff", "--name-only"])?, "b");
    Ok(())
}

#[test]
fn a_deleted_file_and_one_removed_from_the_index_are_committed() -> TestResult {
    let fixture = Fixture::new("commit-gone")?;
    std::fs::remove_file(fixture.repo.join("a"))?;
    fixture.git(&["rm", "-q", "b"])?;
    let tool = fixture.tool(fixture.root());
    let call = call(&tool, "Drop two", &["a", "b"], None);
    let out = ran(&tool, &call);
    assert_eq!(out.status, Status::Ok, "{}", out.text);
    assert_eq!(out.receipt.coverage, Coverage::Whole, "{}", out.text);
    assert_eq!(fixture.git(&["ls-files"])?, "c");
    Ok(())
}

#[test]
fn no_hook_runs_and_the_result_names_those_that_did_not() -> TestResult {
    for hooks_in_tree in [false, true] {
        let fixture = Fixture::new("commit-hooks")?;
        let marker = fixture.home.join("marker");
        let dir = if hooks_in_tree {
            fixture.git(&["config", "core.hooksPath", "hooks"])?;
            fixture.root().join("hooks")
        } else {
            fixture.root().join(".git/hooks")
        };
        for name in ["pre-commit", "commit-msg", "reference-transaction"] {
            fixture.script(&dir.join(name), &marker)?;
        }
        fixture.write("a", "two\n")?;
        let tool = fixture.tool(fixture.root());
        let call = call(&tool, "Say two", &["a"], Some("topic"));
        let out = ran(&tool, &call);
        assert_eq!(out.status, Status::Ok, "{}", out.text);
        assert!(!marker.exists(), "{hooks_in_tree}: {}", out.text);
        assert!(
            out.text
                .contains("hooks not run: pre-commit, commit-msg, reference-transaction"),
            "{}",
            out.text
        );
        assert_eq!(fixture.git(&["symbolic-ref", "--short", "HEAD"])?, "topic");
    }
    Ok(())
}

#[test]
fn a_program_of_the_configuration_inside_the_tree_refuses_and_nothing_is_staged() -> TestResult {
    let settings = [
        ("filter.mark.clean", "./mark.sh"),
        ("filter.mark.process", "sh mark.sh"),
        ("gpg.program", "./mark.sh"),
        ("diff.external", "./mark.sh"),
        ("merge.mine.driver", "sh ./mark.sh %A"),
    ];
    for (key, value) in settings {
        let fixture = Fixture::new("commit-filter")?;
        let marker = fixture.home.join("marker");
        fixture.script(&fixture.root().join("mark.sh"), &marker)?;
        fixture.write(".gitattributes", "a filter=mark\n")?;
        fixture.git(&["config", key, value])?;
        fixture.write("a", "two\n")?;
        let tool = fixture.tool(fixture.root());
        let call = call(&tool, "Say two", &["a"], None);
        let barred = plan_of(&call)?.barred.clone().unwrap_or_default();
        assert!(barred.contains("inside the work tree"), "{key}: {barred}");
        let out = ran(&tool, &call);
        assert_eq!(out.status, Status::Error, "{key}");
        assert!(!marker.exists(), "{key}: {}", out.text);
        std::fs::remove_file(fixture.root().join(".gitattributes"))?;
        assert_eq!(
            fixture.git(&["diff", "--cached", "--name-only"])?,
            "",
            "{key}"
        );
    }
    Ok(())
}

#[test]
fn configuration_read_from_the_tree_refuses() -> TestResult {
    let fixture = Fixture::new("commit-include")?;
    fixture.write("extra.conf", "[core]\nabbrev = 9\n")?;
    let file = fixture.root().join("extra.conf");
    fixture.git(&["config", "include.path", &file.display().to_string()])?;
    fixture.write("a", "two\n")?;
    let tool = fixture.tool(fixture.root());
    let call = call(&tool, "Say two", &["a"], None);
    let barred = plan_of(&call)?.barred.clone().unwrap_or_default();
    assert!(barred.contains("reads configuration from"), "{barred}");
    Ok(())
}

#[test]
fn a_commit_in_a_linked_worktree_lands_on_that_worktrees_branch() -> TestResult {
    let fixture = Fixture::new("commit-linked")?;
    let place = Dir::new("commit-linked-side")?;
    let side = std::fs::canonicalize(&place)?.join("side");
    fixture.git(&[
        "worktree",
        "add",
        "-q",
        "-b",
        "topic",
        &side.display().to_string(),
    ])?;
    let before = fixture.git(&["rev-parse", "main"])?;
    std::fs::write(side.join("a"), "two\n")?;
    let tool = fixture.tool(side.clone());
    let call = call(&tool, "Say two", &["a"], None);
    assert_eq!(plan_of(&call)?.branch.as_deref(), Some("topic"));
    let out = ran(&tool, &call);
    assert_eq!(out.status, Status::Ok, "{}", out.text);
    assert_eq!(out.receipt.coverage, Coverage::Whole, "{}", out.text);
    assert_eq!(
        fixture.git(&["log", "-1", "--format=%s", "topic"])?,
        "Say two"
    );
    assert_eq!(fixture.git(&["rev-parse", "main"])?, before);
    assert_eq!(fixture.git_at(&side, &["status", "--porcelain"])?, "");
    Ok(())
}

#[test]
fn a_session_started_below_the_top_commits_the_paths_it_names_from_there() -> TestResult {
    let fixture = Fixture::new("commit-below")?;
    fixture.write("sub/e", "e\n")?;
    let tool = fixture.tool(fixture.root().join("sub"));
    let call = call(&tool, "Add e", &["e"], None);
    let out = ran(&tool, &call);
    assert_eq!(out.receipt.coverage, Coverage::Whole, "{}", out.text);
    assert_eq!(
        fixture.git(&["show", "--name-only", "--format=", "HEAD"])?,
        "sub/e"
    );
    Ok(())
}

#[test]
fn a_change_since_the_commit_was_shown_refuses_it() -> TestResult {
    let fixture = Fixture::new("commit-moved")?;
    fixture.write("a", "two\n")?;
    let tool = fixture.tool(fixture.root());
    let call = call(&tool, "Say two", &["a"], None);
    fixture.git(&["commit", "-q", "--allow-empty", "-m", "elsewhere"])?;
    let out = ran(&tool, &call);
    assert_eq!(out.status, Status::Error);
    assert!(
        out.text.contains("changed since this commit was shown"),
        "{}",
        out.text
    );
    assert_eq!(fixture.git(&["log", "-1", "--format=%s"])?, "elsewhere");
    Ok(())
}

#[test]
fn each_path_is_placed_where_it_lies() -> TestResult {
    let fixture = Fixture::new("commit-places")?;
    fixture.write("a", "two\n")?;
    fixture.write(".writfold/harness.toml", "")?;
    std::os::unix::fs::symlink(&fixture.home, fixture.repo.join("away"))?;
    let tool = fixture.tool(fixture.root());
    let cases = [
        ("a", Place::Inside),
        ("../x", Place::Outside),
        ("away/.gitconfig", Place::Outside),
        (".git/config", Place::Reserved),
        (".writfold/harness.toml", Place::Reserved),
        ("nothing", Place::Missing),
    ];
    for (path, expected) in cases {
        let call = call(&tool, "x", &[path], None);
        assert_eq!(plan_of(&call)?.places.first(), Some(&expected), "{path}");
    }
    // A folder holds what is reserved too.
    let call = call(&tool, "x", &["."], None);
    assert!(plan_of(&call)?.places.contains(&Place::Reserved));
    Ok(())
}

#[test]
fn a_bad_or_taken_branch_name_is_found() -> TestResult {
    let fixture = Fixture::new("commit-names")?;
    fixture.write("a", "two\n")?;
    let tool = fixture.tool(fixture.root());
    for (name, expected) in [
        ("main", (true, true)),
        ("a..b", (false, false)),
        ("-x", (false, false)),
    ] {
        let call = call(&tool, "x", &["a"], Some(name));
        assert_eq!(plan_of(&call)?.fresh, Some(expected), "{name}");
    }
    Ok(())
}

#[cfg(test)]
mod host;
mod stopped;

/// A submodule `sub` of the fixture that a plain status looks into, with a
/// filter in it that marks each time.
fn submodule(fixture: &Fixture) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let sub = fixture.root().join("sub");
    std::fs::create_dir(&sub)?;
    fixture.git_at(&sub, &["init", "-q"])?;
    std::fs::write(sub.join("f"), "a\n")?;
    fixture.git_at(&sub, &["add", "f"])?;
    fixture.git_at(&sub, &["commit", "-q", "-m", "s"])?;
    let modules = "[submodule \"sub\"]\n\tpath = sub\n\turl = ./sub\n\tignore = none\n";
    fixture.write(".gitmodules", modules)?;
    fixture.git(&["add", ".gitmodules", "sub"])?;
    fixture.git(&["commit", "-q", "-m", "sub"])?;
    let mark = fixture.home.join("mark");
    let script = fixture.home.join("mark.sh");
    fixture.script(&script, &mark)?;
    let filter = script.display().to_string();
    fixture.git_at(&sub, &["config", "filter.marks.clean", &filter])?;
    std::fs::write(sub.join(".git/info/attributes"), "* filter=marks\n")?;
    std::fs::write(sub.join("f"), "a\n")?;
    std::fs::File::options()
        .write(true)
        .open(sub.join("f"))?
        .set_modified(std::time::UNIX_EPOCH)?;
    Ok(mark)
}

#[test]
fn a_commit_looks_into_no_submodule_and_refuses_one_by_name() -> TestResult {
    let fixture = Fixture::new("commit-submodule")?;
    let mark = submodule(&fixture)?;
    fixture.write("a", "two\n")?;
    let tool = fixture.tool(fixture.root());
    let named = call(&tool, "Say two", &["a", "sub"], None);
    let why = plan_of(&named)?.barred.clone().unwrap_or_default();
    assert!(why.starts_with("\"sub\" is a submodule"), "{why}");
    let call = call(&tool, "Say two", &["a"], None);
    let out = ran(&tool, &call);
    assert_eq!(out.receipt.coverage, Coverage::Whole, "{}", out.text);
    assert!(!mark.exists());
    Ok(())
}
