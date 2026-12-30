//! The host's `worktree` against real repositories in a scratch folder, with
//! a home of their own.
use super::*;
use writfold_harness::id::CallId;
use writfold_runtime::testdir::Dir;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// A repository `repo` in a scratch folder, and the operator's home beside.
struct Fixture {
    dir: Dir,
    at: PathBuf,
}

impl Fixture {
    fn new(name: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let dir = Dir::new(&format!("worktree-{name}"))?;
        let at = std::fs::canonicalize(&dir)?;
        let fixture = Fixture { dir, at };
        std::fs::create_dir_all(fixture.at.join("home"))?;
        std::fs::write(
            fixture.at.join("home/.gitconfig"),
            "[user]\nname = Op\nemail = op@example.invalid\n",
        )?;
        fixture.repo("repo")?;
        Ok(fixture)
    }

    fn repo(&self, name: &str) -> TestResult {
        let at = self.at.join(name);
        std::fs::create_dir_all(&at)?;
        std::fs::write(at.join("a"), "one\n")?;
        self.git(&at, &["init", "-q", "-b", "main"])?;
        self.git(&at, &["add", "a"])?;
        self.git(&at, &["commit", "-q", "-m", "first"])?;
        Ok(())
    }

    fn env(&self) -> Vec<(OsString, OsString)> {
        vec![
            ("PATH".into(), std::env::var_os("PATH").unwrap_or_default()),
            ("HOME".into(), self.dir.join("home").into()),
            ("GIT_CONFIG_NOSYSTEM".into(), "1".into()),
        ]
    }

    fn git(&self, at: &Path, args: &[&str]) -> Result<String, Box<dyn std::error::Error>> {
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

    fn tool(&self) -> Worktree {
        let repo = self.at.join("repo");
        Worktree {
            env: self.env(),
            ..Worktree::new(repo.clone(), repo, crate::trees::Trees::default())
        }
    }

    fn script(&self, at: &Path) -> TestResult {
        use std::os::unix::fs::PermissionsExt as _;
        let marker = self.at.join("ran");
        std::fs::create_dir_all(at.parent().ok_or("no parent")?)?;
        std::fs::write(
            at,
            format!("#!/bin/sh\necho ran >> '{}'\ncat\n", marker.display()),
        )?;
        std::fs::set_permissions(at, std::fs::Permissions::from_mode(0o755))?;
        Ok(())
    }
}

/// The call, planned as the host plans it.
fn call(tool: &Worktree, args: serde_json::Value) -> Call {
    let args = args.to_string();
    Call {
        net: false,
        shows: Vec::new(),
        commit: tool.planned(AgentId::MAIN, &args).map(Box::new),
        id: CallId(1),
        agent: AgentId::MAIN,
        tool: "worktree".into(),
        kind: Kind::Worktree,
        subject: "path".into(),
        args,
    }
}

fn topic(path: &str) -> serde_json::Value {
    serde_json::json!({"branch": "topic", "path": path})
}

fn barred(call: &Call) -> String {
    (call.commit.as_deref())
        .and_then(|plan| plan.barred.clone())
        .unwrap_or_default()
}

#[test]
fn the_worktree_is_made_at_the_base_and_no_hook_runs() -> TestResult {
    let fixture = Fixture::new("made")?;
    let repo = fixture.at.join("repo");
    fixture.script(&repo.join(".git/hooks/post-checkout"))?;
    let tool = fixture.tool();
    let shown = call(&tool, topic("../repo-topic"));
    let plan = shown.commit.as_deref().ok_or("not planned")?;
    assert_eq!(plan.barred, None);
    let made = plan.made.as_ref().ok_or("no worktree planned")?;
    let new = fixture.at.join("repo-topic");
    assert_eq!(made.path, new.display().to_string());
    assert_eq!(made.repository, repo.display().to_string());
    assert!(!new.exists(), "planning makes nothing");
    let done = crate::tools::tried(
        &tool,
        &shown,
        &writfold_harness::tool::Allowed::host(Vec::new()),
        &mut |_| {},
    );
    assert_eq!(done.status, Status::Ok, "{}", done.text);
    assert_eq!(done.receipt.coverage, Coverage::Whole, "{}", done.text);
    assert!(
        done.text.contains("hooks not run: post-checkout"),
        "{}",
        done.text
    );
    assert!(!fixture.at.join("ran").exists(), "the hook ran");
    let on = fixture.git(&new, &["symbolic-ref", "--short", "HEAD"])?;
    assert_eq!(on, "topic");
    assert_eq!(std::fs::read_to_string(new.join("a"))?, "one\n");
    // The index is from a later second than the checkout, so no status has
    // to read the files again (#1368).
    use std::os::unix::fs::MetadataExt as _;
    let index = repo.join(".git/worktrees/repo-topic/index").metadata()?;
    assert!(index.mtime() > new.join("a").metadata()?.mtime());
    Ok(())
}

#[test]
fn each_refusal_has_its_line_and_makes_nothing() -> TestResult {
    let fixture = Fixture::new("refused")?;
    let repo = fixture.at.join("repo");
    fixture.repo("other")?;
    fixture.repo("repo/nested")?;
    fixture.git(&repo, &["branch", "taken"])?;
    let tool = fixture.tool();
    let cases = [
        (topic("../other"), "exists already"),
        (topic("inside"), "not a new folder beside"),
        (topic("../repo-x/deeper"), "not a new folder beside"),
        (topic("/nonexistent/x"), "not a new folder beside"),
        (
            serde_json::json!({"branch": "taken", "path": "../x"}),
            "exists already",
        ),
        (
            serde_json::json!({"branch": "-b", "path": "../x"}),
            "not a branch name",
        ),
        (
            serde_json::json!({"branch": "topic", "base": "nowhere", "path": "../x"}),
            "not a commit that is here",
        ),
        (
            serde_json::json!({"branch": "topic", "repository": "../other", "path": "../x"}),
            "not the repository of the work tree, a work folder, or a shown folder",
        ),
        (
            serde_json::json!({"branch": "topic", "repository": "nested", "path": "x"}),
            "not the repository of the work tree, a work folder, or a shown folder",
        ),
    ];
    for (args, line) in cases {
        let what = args.to_string();
        let shown = call(&tool, args);
        assert!(barred(&shown).contains(line), "{what}: {}", barred(&shown));
        let done = crate::tools::tried(
            &tool,
            &shown,
            &writfold_harness::tool::Allowed::host(Vec::new()),
            &mut |_| {},
        );
        assert_ne!(done.status, Status::Ok, "{what}");
    }
    assert!(!fixture.at.join("x").exists());
    assert_eq!(fixture.git(&repo, &["branch", "--list", "topic"])?, "");
    Ok(())
}

#[test]
fn a_work_folders_repository_takes_one_too() -> TestResult {
    let fixture = Fixture::new("folder")?;
    fixture.repo("other")?;
    let other = fixture.at.join("other");
    let tool = fixture.tool();
    tool.work.set(&[other.display().to_string()]);
    let args = serde_json::json!({"branch": "topic", "path": "../other-topic",
        "repository": other.display().to_string()});
    let shown = call(&tool, args);
    let plan = shown.commit.as_deref().ok_or("not planned")?;
    assert_eq!(plan.barred, None);
    assert_eq!(plan.folder, Some(other.display().to_string()));
    let done = crate::tools::tried(
        &tool,
        &shown,
        &writfold_harness::tool::Allowed::host(Vec::new()),
        &mut |_| {},
    );
    assert_eq!(done.status, Status::Ok, "{}", done.text);
    assert!(fixture.at.join("other-topic/a").is_file());
    Ok(())
}

#[test]
fn a_shown_repository_takes_a_worktree_without_becoming_a_work_folder() -> TestResult {
    let fixture = Fixture::new("shown")?;
    fixture.repo("other")?;
    let other = fixture.at.join("other");
    let tool = fixture.tool();
    tool.shown.set(&[other.display().to_string()]);
    let args = serde_json::json!({"branch": "topic", "path": "../other-topic",
        "repository": other.display().to_string()});
    let shown = call(&tool, args);
    let plan = shown.commit.as_deref().ok_or("not planned")?;
    assert_eq!(plan.barred, None);
    assert_eq!(plan.folder, None, "shown repo is not a work folder");
    let done = crate::tools::tried(
        &tool,
        &shown,
        &writfold_harness::tool::Allowed::host(Vec::new()),
        &mut |_| {},
    );
    assert_eq!(done.status, Status::Ok, "{}", done.text);
    assert!(fixture.at.join("other-topic/a").is_file());
    assert!(
        tool.work.list().is_empty(),
        "shown repo never becomes a work folder"
    );
    Ok(())
}

#[test]
fn a_filter_the_base_would_supply_refuses() -> TestResult {
    let fixture = Fixture::new("filter")?;
    let repo = fixture.at.join("repo");
    fixture.script(&repo.join("smudge.sh"))?;
    fixture.git(&repo, &["add", "smudge.sh"])?;
    fixture.git(&repo, &["commit", "-q", "-m", "script"])?;
    std::fs::remove_file(repo.join("smudge.sh"))?;
    fixture.git(&repo, &["config", "filter.x.smudge", "./smudge.sh"])?;
    let shown = call(&fixture.tool(), topic("../repo-topic"));
    assert!(
        barred(&shown).contains("from the base"),
        "{}",
        barred(&shown)
    );
    Ok(())
}

#[test]
fn a_change_since_it_was_shown_refuses_it() -> TestResult {
    let fixture = Fixture::new("changed")?;
    let repo = fixture.at.join("repo");
    let tool = fixture.tool();
    let shown = call(&tool, topic("../repo-topic"));
    std::fs::write(repo.join("a"), "two\n")?;
    fixture.git(&repo, &["commit", "-qam", "moved"])?;
    let done = crate::tools::tried(
        &tool,
        &shown,
        &writfold_harness::tool::Allowed::host(Vec::new()),
        &mut |_| {},
    );
    assert!(done.text.contains("changed since"), "{}", done.text);
    assert!(!fixture.at.join("repo-topic").exists());
    Ok(())
}
