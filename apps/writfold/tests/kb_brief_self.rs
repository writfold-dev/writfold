//! `brief` and `stale` at the root of a repository that is its own KB
//! (#339), through the real binary: a KB-wide brief is headed by a `kb`
//! row, never a project's (the projects' rows follow it); it lists every
//! open run up to its limit and counts the rest in a note naming
//! `runs --open`; and `stale` with nothing stale says which citations it
//! checked and found fresh.
use std::path::{Path, PathBuf};
use std::process::Command;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

struct Demo(PathBuf);

impl Drop for Demo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn sh(dir: &Path, demo: &Demo, script: &str) -> Result<(String, i32)> {
    let path = format!(
        "{}:{}",
        demo.0.join("bin").display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let out = Command::new("sh")
        .args(["-c", script])
        .current_dir(dir)
        .env("PATH", path)
        .env("DEMO", &demo.0)
        .env("HOME", demo.0.join("home"))
        .env("XDG_CONFIG_HOME", demo.0.join("home"))
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.invalid")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.invalid")
        .env_remove("WRITFOLD_KB")
        .env_remove("WRITFOLD_KB_REPOS")
        .env_remove("WRITFOLD_SESSION")
        .env_remove("CLAUDE_ENV_FILE")
        .output()?;
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    Ok((text, out.status.code().unwrap_or(-1)))
}

/// A code repository that is its own KB (`docs/` is its one project, by
/// the layout's rule), citing a mapped source repository at its present
/// blob, with `runs` open runs, each in its own session.
fn demo(name: &str, runs: usize) -> Result<Demo> {
    let dir = std::env::temp_dir().join(format!("writfold-brief-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let d = Demo(dir.clone());
    std::fs::create_dir_all(dir.join("bin"))?;
    std::fs::create_dir_all(dir.join("home"))?;
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_writfold"), dir.join("bin/writfold"))?;
    let setup = format!(
        r#"set -e
mkdir -p "$DEMO/src/alpha" && cd "$DEMO/src/alpha" && git init -q -b main
echo 'fn alpha() {{}}' > f1.rs && git add -A && git commit -qm c1
mkdir -p "$DEMO/harbor/docs/research" "$DEMO/harbor/src" && cd "$DEMO/harbor" && git init -q -b main
writfold kb init >/dev/null
echo 'fn main() {{}}' > src/main.rs
printf '# Batch writes\n\n⟦cite kind=code repo=alpha url=https://example.invalid/alpha.git rev=%s path=f1.rs L=1-1 blob=%s⟧\n' \
  "$(git -C "$DEMO/src/alpha" rev-parse HEAD)" "$(git -C "$DEMO/src/alpha" rev-parse HEAD:f1.rs)" > docs/research/batch-writes.md
git add -A && git commit -qm harbor
mkdir -p .git/writfold && printf 'alpha %s\n' "$DEMO/src/alpha/.git" > .git/writfold/repos
i=1; while [ $i -le {runs} ]; do
  WRITFOLD_SESSION=session-$i writfold kb checkpoint --new-run --project harbor --task "Task $i" --note "note $i" >/dev/null
  i=$((i + 1))
done
"#
    );
    let (text, exit) = sh(&dir, &d, &setup)?;
    assert_eq!(exit, 0, "{text}");
    Ok(d)
}

fn json(text: &str) -> Result<serde_json::Value> {
    Ok(serde_json::from_str(text.trim())?)
}

/// The IDs of the `run` rows, in order.
fn run_ids(answer: &serde_json::Value) -> Vec<String> {
    answer["rows"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["kind"] == "run")
        .filter_map(|r| r["id"].as_str().map(str::to_owned))
        .collect()
}

#[test]
fn a_kb_wide_brief_is_headed_by_the_kb_and_lists_every_open_run() -> Result {
    let d = demo("two", 2)?;
    let kb = d.0.join("harbor");
    let (text, exit) = sh(&kb, &d, "writfold kb brief")?;
    assert_eq!(exit, 0, "{text}");
    let first = text.lines().next().unwrap_or_default();
    assert_eq!(first, "kb . KB-wide brief: 1 project(s)", "{text}");
    // The KB's projects follow as rows, as before: listed, not the subject.
    let second = text.lines().nth(1).unwrap_or_default();
    assert!(second.starts_with("project project:docs "), "{text}");
    assert!(
        text.contains("] Task 1 (checkpoint ") && text.contains("] Task 2 (checkpoint "),
        "{text}"
    );
    assert!(!text.contains("left out of the brief"), "{text}");

    let (out, _) = sh(&kb, &d, "writfold kb brief --json")?;
    let answer = json(&out)?;
    assert_eq!(answer["rows"][0]["kind"], "kb", "{out}");
    assert_eq!(answer["rows"][0]["id"], ".", "{out}");
    assert_eq!(answer["rows"][0]["section"], "header", "{out}");
    assert_eq!(answer["rows"][1]["kind"], "project", "{out}");
    assert_eq!(run_ids(&answer).len(), 2, "{out}");

    // A project-scoped brief keeps its project header.
    let (text, _) = sh(&kb, &d, "writfold kb brief docs")?;
    assert!(text.starts_with("project project:docs"), "{text}");
    Ok(())
}

#[test]
fn open_runs_past_the_limit_are_counted_and_the_newest_listed() -> Result {
    let d = demo("eight", 8)?;
    let kb = d.0.join("harbor");
    let (out, _) = sh(&kb, &d, "writfold kb brief --json")?;
    let answer = json(&out)?;
    let shown = run_ids(&answer);
    // The newest run with its checkpoint, then five more open runs.
    assert_eq!(shown.len(), 6, "{out}");
    let notes = answer["notes"].to_string();
    assert!(
        notes.contains(
            "2 more open run(s) left out of the brief (it lists 5, newest first); `writfold kb runs --open` lists them all"
        ),
        "{out}"
    );
    // Listed in `runs --open`'s order, and the two left out are its oldest.
    let (all, _) = sh(&kb, &d, "writfold kb runs --open --json")?;
    let order: Vec<String> = run_ids(&json(&all)?)
        .into_iter()
        .filter(|id| *id != shown[0])
        .collect();
    assert_eq!(order.len(), 7, "{all}");
    assert_eq!(&shown[1..], &order[..5], "{out}\n{all}");

    let (text, _) = sh(&kb, &d, "writfold kb brief")?;
    assert!(
        text.contains("# note: 2 more open run(s) left out of the brief"),
        "{text}"
    );
    Ok(())
}

#[test]
fn stale_with_nothing_stale_names_what_it_found_fresh() -> Result {
    let d = demo("fresh", 0)?;
    let kb = d.0.join("harbor");
    let (text, exit) = sh(&kb, &d, "writfold kb stale")?;
    assert_eq!(exit, 0, "{text}");
    assert!(
        text.contains(
            "# note: 1 of 1 checked citation(s) found fresh: code:alpha:f1.rs:1-1 @docs/research/batch-writes.md:3"
        ),
        "{text}"
    );
    assert!(text.contains("checked=1 stale=0 unverifiable=0"), "{text}");
    // JSON: the same note; rows and counts as before.
    let (out, _) = sh(&kb, &d, "writfold kb stale --json")?;
    let answer = json(&out)?;
    assert_eq!(answer["rows"], serde_json::json!([]), "{out}");
    assert!(answer["notes"].to_string().contains("found fresh"), "{out}");
    // Offline checks no code citation, so it claims nothing fresh.
    let (text, _) = sh(&kb, &d, "writfold kb stale --offline")?;
    assert!(!text.contains("found fresh"), "{text}");
    Ok(())
}
