//! One KB, several projects (#1582): the clone's shared current-run pointer
//! is followed into a repository only when the run is about it. A pointer
//! set in the work tree or by the session is followed as before.
mod own_home;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};

type Result<T = (), E = Box<dyn std::error::Error>> = std::result::Result<T, E>;
const NOTE: &str = "ALPHA-ONLY-NOTE";

/// A KB with the projects `alpha` and `beta`, a repository of each, one of
/// a third remote, one with no remote, a second work tree of alpha's, and a
/// folder that is no repository. A run of `alpha` is current: its shared
/// pointer only, as a run made in the KB leaves it.
struct World {
    root: PathBuf,
    kb: PathBuf,
    run: String,
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn git(at: &Path, args: &[&str]) -> Result {
    let ok = own_home::command("git")
        .current_dir(at)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.invalid")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.invalid")
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .stdout(Stdio::null())
        .status()?
        .success();
    ok.then_some(())
        .ok_or_else(|| format!("git {args:?}").into())
}

fn repository(at: &Path, remote: Option<&str>) -> Result {
    fs::create_dir_all(at)?;
    git(at, &["init", "-q"])?;
    fs::write(at.join("file"), "x\n")?;
    git(at, &["add", "-A"])?;
    git(at, &["commit", "-q", "-m", "one"])?;
    if let Some(url) = remote {
        git(at, &["remote", "add", "origin", url])?;
    }
    Ok(())
}

impl World {
    fn new(name: &str) -> Result<Self> {
        let dir = std::env::temp_dir().join(format!("writfold-proj-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("home"))?;
        let root = fs::canonicalize(dir)?;
        let kb = root.join("kb");
        let assets = kb.join("inventory/assets");
        fs::create_dir_all(&assets)?;
        for project in ["alpha", "beta"] {
            fs::create_dir_all(kb.join(project))?;
            fs::write(kb.join(project).join("STATUS.md"), format!("# {project}\n"))?;
            fs::write(
                assets.join(format!("{project}-repo.json")),
                format!(
                    "{{\"id\": \"{project}-repo\", \"kind\": \"repository\", \"name\": \"{project}\", \
                     \"locator\": \"https://example.invalid/org/{project}\", \"projects\": [\"{project}\"]}}\n"
                ),
            )?;
        }
        git(&kb, &["init", "-q"])?;
        git(&kb, &["add", "-A"])?;
        git(&kb, &["commit", "-q", "-m", "kb"])?;
        repository(&root.join("a"), Some("git@example.invalid:org/alpha.git"))?;
        repository(&root.join("b"), Some("https://example.invalid/org/beta"))?;
        repository(&root.join("c"), Some("https://example.invalid/other/gamma"))?;
        repository(&root.join("bare-of-remote"), None)?;
        git(&root.join("a"), &["worktree", "add", "-q", "../a2"])?;
        fs::create_dir_all(root.join("plain"))?;
        let mut world = Self {
            root,
            kb,
            run: String::new(),
        };
        let made = world.ok(
            "kb",
            &[
                "checkpoint",
                "--new-run",
                "--project",
                "alpha",
                "--task",
                "alpha work",
                "--note",
                NOTE,
            ],
            &[],
        )?;
        world.run = made
            .split_whitespace()
            .find(|word| word.starts_with("run-"))
            .ok_or("no run")?
            .to_owned();
        Ok(world)
    }

    /// `writfold kb args --kb KB` in `place`; a hook takes its KB by name.
    fn output(
        &self,
        place: &str,
        args: &[&str],
        env: &[(&str, &str)],
        stdin: &str,
    ) -> Result<Output> {
        let mut command = own_home::command(env!("CARGO_BIN_EXE_writfold"));
        command.arg("kb").args(args);
        if args.first() != Some(&"hook") {
            command.arg("--kb").arg(&self.kb);
        }
        command
            .current_dir(self.root.join(place))
            .env("HOME", self.root.join("home"))
            .env("XDG_CONFIG_HOME", self.root.join("home"))
            .env_remove("WRITFOLD_KB")
            .env_remove("WRITFOLD_SESSION")
            .env_remove("CLAUDE_ENV_FILE")
            .env("CLAUDE_PLUGIN_OPTION_KB_ROOT", &self.kb)
            .env("WRITFOLD_HOOK_DEADLINE_MS", "600000")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (key, value) in env {
            command.env(key, value);
        }
        let mut child = command.spawn()?;
        child
            .stdin
            .take()
            .ok_or("stdin")?
            .write_all(stdin.as_bytes())?;
        Ok(child.wait_with_output()?)
    }

    fn ok(&self, place: &str, args: &[&str], env: &[(&str, &str)]) -> Result<String> {
        let out = self.output(place, args, env, "")?;
        if !out.status.success() {
            return Err(format!("{args:?}: {}", String::from_utf8_lossy(&out.stderr)).into());
        }
        Ok(String::from_utf8(out.stdout)?)
    }

    fn hook(&self, event: &str, place: &str, session: &str) -> Result<String> {
        let input = format!(
            "{{\"session_id\": \"{session}\", \"last_assistant_message\": \"done\", \"cwd\": \"{}\"}}",
            self.root.join(place).display()
        );
        let out = self.output(place, &["hook", event], &[], &input)?;
        Ok(String::from_utf8(out.stdout)?)
    }

    fn draft(&self, session: &str) -> Result<String> {
        let at = format!(".git/writfold/drafts/{session}.json");
        Ok(fs::read_to_string(self.kb.join(at))?)
    }

    fn not_taken(&self) -> String {
        format!(
            "run {} (alpha) was not taken: no asset of alpha names this repository",
            self.run
        )
    }
}

#[test]
fn the_shared_pointer_is_not_followed_into_a_repository_of_another_project() -> Result {
    let w = World::new("other")?;
    for place in ["b", "c", "bare-of-remote"] {
        let start = w.hook("session-start", place, "s-1")?;
        assert!(!start.contains(NOTE), "{place}: {start}");
        assert!(!start.contains("Current run"), "{place}: {start}");
        assert!(start.contains(&w.not_taken()), "{place}: {start}");
        let take = format!("kb resume {} --here", w.run);
        assert!(start.contains(&take), "{place}: {start}");

        let brief = w.output(place, &["brief"], &[], "")?;
        let brief = String::from_utf8(brief.stdout)?;
        assert!(!brief.contains(NOTE), "{place}: {brief}");
        assert!(brief.contains(&w.not_taken()), "{place}: {brief}");

        let resume = w.output(place, &["resume"], &[], "")?;
        let resume = String::from_utf8(resume.stdout)?;
        assert!(!resume.contains(NOTE), "{place}: {resume}");
        assert!(resume.contains(&w.not_taken()), "{place}: {resume}");

        let session = format!("s-{place}");
        w.hook("stop", place, &session)?;
        let draft = w.draft(&session)?;
        assert!(!draft.contains(&w.run), "{place}: {draft}");
    }
    Ok(())
}

#[test]
fn it_is_followed_where_the_run_is_about_the_place_or_none_is_named() -> Result {
    let w = World::new("same")?;
    // A work tree of the project, the KB, and a folder that is no repository.
    for place in ["a", "a2", "kb", "plain"] {
        let start = w.hook("session-start", place, "s-1")?;
        assert!(start.contains(NOTE), "{place}: {start}");
        assert!(!start.contains("was not taken"), "{place}: {start}");
        let brief = w.output(place, &["brief"], &[], "")?;
        let brief = String::from_utf8(brief.stdout)?;
        assert!(!brief.contains("was not taken"), "{place}: {brief}");
    }
    // A run that names no project is taken as before.
    let month = format!("{}-{}", &w.run[4..8], &w.run[8..10]);
    let manifest =
        w.kb.join("runs")
            .join(&month)
            .join(&w.run)
            .join("manifest.json");
    let text = fs::read_to_string(&manifest)?;
    let mut value: serde_json::Value = serde_json::from_str(&text)?;
    value.as_object_mut().ok_or("manifest")?.remove("project");
    fs::write(&manifest, format!("{value}\n"))?;
    let start = w.hook("session-start", "c", "s-2")?;
    assert!(start.contains(NOTE), "{start}");
    assert!(!start.contains("was not taken"), "{start}");
    Ok(())
}

#[test]
fn a_run_taken_on_purpose_is_the_current_run_there() -> Result {
    let w = World::new("here")?;
    w.ok("c", &["resume", &w.run, "--here"], &[])?;
    let start = w.hook("session-start", "c", "s-1")?;
    assert!(start.contains(NOTE), "{start}");
    assert!(!start.contains("was not taken"), "{start}");
    // By the tree's pointer: the other repository still does not take it.
    let start = w.hook("session-start", "b", "s-1")?;
    assert!(!start.contains(NOTE), "{start}");
    // By the session's pointer: that session takes it there too.
    w.ok(
        "b",
        &["resume", &w.run, "--here"],
        &[("WRITFOLD_SESSION", "s-9")],
    )?;
    assert!(
        w.hook("session-start", "bare-of-remote", "s-9")?
            .contains(NOTE)
    );
    Ok(())
}

#[test]
fn a_checkpoint_naming_no_run_does_not_write_into_another_projects() -> Result {
    let w = World::new("write")?;
    let month = format!("{}-{}", &w.run[4..8], &w.run[8..10]);
    let cp_dir =
        w.kb.join("runs")
            .join(&month)
            .join(&w.run)
            .join("checkpoints");
    let read_all = || -> Result<String> {
        let mut names: Vec<_> = fs::read_dir(&cp_dir)?.flatten().map(|e| e.path()).collect();
        names.sort();
        let mut all = String::new();
        for p in names {
            all.push_str(&fs::read_to_string(p)?);
        }
        Ok(all)
    };
    let before = read_all()?;
    // `b` is known to be beta's: refused, nothing written, both ways named.
    let out = w.output("b", &["checkpoint", "--note", "from-beta"], &[], "")?;
    let said = String::from_utf8(out.stderr)?;
    assert_eq!(out.status.code(), Some(3), "{said}");
    assert!(said.contains("--new-run --project beta"), "{said}");
    assert!(said.contains(&format!("--run {}", w.run)), "{said}");
    assert_eq!(read_all()?, before);
    // A repository no asset names is nobody's: as before.
    for place in ["c", "bare-of-remote", "a", "plain"] {
        let note = format!("from-{place}");
        w.ok(place, &["checkpoint", "--note", &note], &[])?;
        assert!(read_all()?.contains(&note), "{place}");
    }
    // Named, the run is written from there.
    w.ok(
        "b",
        &["checkpoint", "--note", "on-purpose", "--run", &w.run],
        &[],
    )?;
    assert!(read_all()?.contains("on-purpose"));
    Ok(())
}

#[test]
fn guard_gate_and_checkpoint_refuse_other_project_shared_pointer() -> Result {
    let w = World::new("guard-gate")?;
    let guards_dir = w.kb.join(".writfold/guards");
    let gates_dir = w.kb.join(".writfold/gates");
    fs::create_dir_all(&guards_dir)?;
    fs::create_dir_all(&gates_dir)?;
    fs::write(
        guards_dir.join("need-run.toml"),
        "schema = \"writfold-guard-rule/1\"\nid = \"need-run\"\nevent = \"pre-tool-use\"\n\
         commands = [\"git commit\"]\nrequire = [\"run.current\"]\naction = \"deny\"\n",
    )?;
    fs::write(
        gates_dir.join("passes.toml"),
        "schema = \"writfold-gate/1\"\nid = \"passes\"\nversion = 1\nclass = \"mechanical\"\n\
         timeout_seconds = 30\nscope = [\"**\"]\nargv = [\"true\"]\naccept = [\"satisfied\"]\n",
    )?;
    let month = format!("{}-{}", &w.run[4..8], &w.run[8..10]);
    let receipts_dir = w.kb.join("runs").join(&month).join(&w.run).join("gates");
    let resume_hint = format!("writfold kb resume {} --here", w.run);

    // 1. In `b` (beta's repo), `run.current` guard refuses and names the run + resume --here.
    let commit_in = |place: &str| -> Result<String> {
        let input = format!(
            "{{\"session_id\": \"s-guard\", \"hook_event_name\": \"PreToolUse\", \
             \"tool_name\": \"Bash\", \"tool_input\": {{\"command\": \"git commit -m x\"}}, \
             \"cwd\": \"{}\"}}",
            w.root.join(place).display()
        );
        let out = w.output(place, &["hook", "pre-tool-use"], &[], &input)?;
        Ok(String::from_utf8(out.stdout)?)
    };
    let denied_b = commit_in("b")?;
    assert!(denied_b.contains("deny"), "b should deny: {denied_b}");
    assert!(denied_b.contains(&w.run), "b should name run: {denied_b}");
    assert!(
        denied_b.contains(&resume_hint),
        "b should name resume --here: {denied_b}"
    );

    // 2. In `c` (unnamed remote), `bare-of-remote`, and `a` (alpha's repo), `run.current` passes.
    for place in ["a", "c", "bare-of-remote"] {
        let passed = commit_in(place)?;
        assert!(
            !passed.contains("deny"),
            "{place} should pass under #1612: {passed}"
        );
    }

    // 3. `gate run` without `--run` in `b` is refused, names run + resume --here, writes no receipt.
    let gate_b = w.output("b", &["gate", "run", "passes"], &[], "")?;
    let gate_b_err = String::from_utf8(gate_b.stderr)?;
    assert_eq!(gate_b.status.code(), Some(3), "{gate_b_err}");
    assert!(gate_b_err.contains(&w.run), "{gate_b_err}");
    assert!(gate_b_err.contains(&resume_hint), "{gate_b_err}");
    let receipt_count = fs::read_dir(&receipts_dir)
        .map(|d| d.flatten().count())
        .unwrap_or(0);
    assert_eq!(receipt_count, 0, "refused gate run must write no receipt");

    // 4. `checkpoint` without `--run` in `b` names run + resume --here.
    let cp_b = w.output("b", &["checkpoint", "--note", "from-beta-1612"], &[], "")?;
    let cp_b_err = String::from_utf8(cp_b.stderr)?;
    assert_eq!(cp_b.status.code(), Some(3), "{cp_b_err}");
    assert!(cp_b_err.contains(&w.run), "{cp_b_err}");
    assert!(cp_b_err.contains(&resume_hint), "{cp_b_err}");

    // 5. `gate run` in `c` (unnamed) still follows the shared pointer as today.
    w.ok("c", &["gate", "run", "passes"], &[])?;
    let receipt_count_after = fs::read_dir(&receipts_dir)
        .map(|d| d.flatten().count())
        .unwrap_or(0);
    assert_eq!(receipt_count_after, 1);

    // 6. When the run names no project, `b` follows the shared pointer as today.
    let manifest =
        w.kb.join("runs")
            .join(&month)
            .join(&w.run)
            .join("manifest.json");
    let text = fs::read_to_string(&manifest)?;
    let mut value: serde_json::Value = serde_json::from_str(&text)?;
    value.as_object_mut().ok_or("manifest")?.remove("project");
    fs::write(&manifest, format!("{value}\n"))?;
    let passed_no_proj = commit_in("b")?;
    assert!(
        !passed_no_proj.contains("deny"),
        "run without project should pass in b: {passed_no_proj}"
    );
    Ok(())
}
