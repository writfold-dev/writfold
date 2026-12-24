//! A work folder (#1293) through a whole session with the fake provider:
//! the session is started in one repository, and a linked worktree of
//! another is read, edited, built in and committed to with no `outside`.
mod fake;

use fake::{calls, done, serve};
use std::path::{Path, PathBuf};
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

/// Repository `a`, repository `b` with a linked worktree `b-topic`, and an
/// operator's home beside them. The home is the test's own.
struct World {
    dir: Dir,
    folder: PathBuf,
}

impl World {
    fn new(name: &str) -> TestResult<World> {
        let dir = Dir::new(&format!("work-{name}"))?;
        std::fs::create_dir_all(dir.join("tmp"))?;
        for repo in ["a", "b"] {
            let at = dir.join(repo);
            put(&at.join("file"), "one\n")?;
            git(&at, &["init", "-q", "-b", "main"])?;
            git(&at, &["add", "file"])?;
            git(&at, &["commit", "-q", "-m", "fixture"])?;
        }
        std::fs::create_dir_all(dir.join("a/inventory/assets"))?;
        git(
            &dir.join("b"),
            &["worktree", "add", "-q", "-b", "topic", "../b-topic"],
        )?;
        put(
            &dir.join("home/.gitconfig"),
            "[user]\nname = Op\nemail = op@example.invalid\n",
        )?;
        // A commit is its own question, once per branch; it is held here so
        // that nothing but a folder could be asked.
        put(
            &dir.join("home/.config/writfold/harness.toml"),
            "schema = \"writfold-harness/1\"\n[effects]\ncommit = \"held\"\n",
        )?;
        let folder = std::fs::canonicalize(dir.join("b-topic"))?;
        Ok(World { dir, folder })
    }

    /// One session in repository `a`, with `work` as its `--work` folders,
    /// in which the model makes `asked` and then says Done. No operator is
    /// there: whatever would ask is refused and says so.
    fn session(&self, work: &[&Path], asked: &[(&str, serde_json::Value)]) -> TestResult<String> {
        let kb = self.dir.join("a");
        let mut streams: Vec<String> = (asked.iter())
            .map(|(name, arguments)| calls(name, &arguments.to_string()))
            .collect();
        streams.push(done());
        let (base, seen) = serve(streams)?;
        let mut session = command(env!("CARGO_BIN_EXE_writfold-agent"));
        session
            .env("TMPDIR", self.dir.join("tmp"))
            .env("HOME", self.dir.join("home"))
            .env("XDG_CONFIG_HOME", "/nonexistent/writfold-test-config")
            .env("XDG_STATE_HOME", self.dir.join("state"))
            .env("OPENAI_BASE_URL", base)
            .env("OPENAI_API_KEY", "test-key")
            .current_dir(&kb)
            .arg("--kb")
            .arg(&kb)
            .args(["--session", "s-work", "--model", "openai"]);
        for folder in work {
            session.arg("--work").arg(folder);
        }
        let out = session.args(["--prompt", "Go."]).output()?;
        let sent = seen.lock().map(|all| all.join("\n")).unwrap_or_default();
        Ok(String::from_utf8_lossy(&out.stdout).into_owned()
            + &String::from_utf8_lossy(&out.stderr)
            + &sent)
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.folder.join(name)).unwrap_or_default()
    }
}

#[test]
fn a_linked_worktree_elsewhere_is_edited_built_and_committed_with_no_question() -> TestResult {
    let world = World::new("case")?;
    let folder = &world.folder;
    let at = folder.display().to_string();
    let file = folder.join("file").display().to_string();
    // The build reads the work tree's Git state, and can write none of it.
    let build = format!(
        "cd '{at}' && git log -1 --format=%s > built && cat file >> built && \
         common=$(git rev-parse --git-common-dir) && \
         if touch \"$common/x\" \"$(git rev-parse --git-dir)/x\" 2>/dev/null; \
         then echo wrote-git >> built; fi"
    );
    let text = world.session(
        &[folder],
        &[
            ("read", serde_json::json!({"path": file})),
            (
                "edit",
                serde_json::json!({"path": file, "before": "one", "after": "two"}),
            ),
            (
                "run",
                serde_json::json!({"command": format!("touch '{at}/unasked' || true")}),
            ),
            ("run", serde_json::json!({"command": build, "write": [at]})),
            (
                "commit",
                serde_json::json!({"message": "Say two", "paths": [file]}),
            ),
        ],
    )?;
    assert!(text.contains("now a work folder"), "{text}");
    assert!(!folder.join("unasked").exists(), "read-only: {text}");
    assert_eq!(world.read("file"), "two\n", "{text}");
    assert_eq!(world.read("built"), "fixture\ntwo\n", "{text}");
    let last = git(folder, &["log", "-1", "--format=%s %an"])?;
    assert_eq!(last, "Say two Op", "{text}");
    assert_eq!(
        git(folder, &["status", "--porcelain"])?,
        "?? built",
        "{text}"
    );
    for repo in ["a", "b"] {
        let head = git(&world.dir.join(repo), &["log", "-1", "--format=%s"])?;
        assert_eq!(head, "fixture", "{repo}: {text}");
    }
    assert!(!text.contains("there is no operator"), "{text}");
    Ok(())
}

#[test]
fn without_the_folder_none_of_it_is_reached() -> TestResult {
    let world = World::new("without")?;
    let at = world.folder.display().to_string();
    let file = world.folder.join("file").display().to_string();
    let text = world.session(
        &[],
        &[
            ("edit", serde_json::json!({"path": file, "create": "two\n"})),
            (
                "run",
                serde_json::json!({"command": format!("touch '{at}/built'"),
                    "write": [at], "why": "build"}),
            ),
        ],
    )?;
    assert!(!world.folder.join("built").exists(), "{text}");
    assert_eq!(world.read("file"), "one\n", "{text}");
    assert!(text.contains("there is no operator"), "{text}");
    Ok(())
}

#[test]
fn the_home_folder_and_a_folder_holding_the_tree_are_refused_at_the_flag() -> TestResult {
    let world = World::new("refused")?;
    let home = world.dir.join("home");
    let above = world.dir.join("");
    let text = world.session(&[&home, &above], &[])?;
    assert_eq!(
        text.matches("is not a work folder: it").count(),
        2,
        "{text}"
    );
    assert!(!text.contains("now a work folder"), "{text}");
    Ok(())
}
