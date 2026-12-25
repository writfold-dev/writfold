//! The KB's own reads of Git run no program a repository's configuration
//! names (#1440): every filter is off, one that is `required` too, so a
//! filtered KB file is compared as it lies on disk. Line-end conversion is
//! Git's own and stays. Through the real binary.
mod own_home;
use std::path::{Path, PathBuf};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

struct Kb(PathBuf);

impl Drop for Kb {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(dir: &Path, program: &str, args: &[&str]) -> Result<String> {
    let out = own_home::command(program)
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.invalid")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.invalid")
        .env_remove("WRITFOLD_KB")
        .env_remove("WRITFOLD_SESSION")
        .output()?;
    let said =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    match out.status.success() {
        true => Ok(said),
        false => Err(format!("{program} {args:?}: {said}").into()),
    }
}

fn writfold(dir: &Path, args: &[&str]) -> Result<String> {
    run(dir, env!("CARGO_BIN_EXE_writfold"), args)
}

fn kb(name: &str) -> Result<Kb> {
    let dir = std::env::temp_dir().join(format!("writfold-programs-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    let kb = Kb(dir);
    run(&kb.0, "git", &["init", "-q", "-b", "main"])?;
    writfold(&kb.0, &["kb", "init"])?;
    std::fs::create_dir_all(kb.0.join("p/research"))?;
    std::fs::write(
        kb.0.join("p/research/note.md"),
        "# Original heading\n\nbody\n",
    )?;
    run(&kb.0, "git", &["add", "-A"])?;
    run(&kb.0, "git", &["commit", "-qm", "one"])?;
    Ok(kb)
}

#[test]
fn a_filter_the_configuration_names_runs_in_no_read_of_the_kb() -> Result {
    let kb = kb("filter")?;
    let mark = kb.0.join(".git/ran");
    // It runs when it is asked to, and hands on something else.
    let filter = format!("sh -c 'echo ran >> {}; echo other'", mark.display());
    for key in ["filter.f.clean", "filter.f.smudge", "filter.f.process"] {
        run(&kb.0, "git", &["config", key, &filter])?;
    }
    run(&kb.0, "git", &["config", "filter.f.required", "true"])?;
    std::fs::write(kb.0.join(".git/info/attributes"), "*.md filter=f\n")?;
    let note = kb.0.join("p/research/note.md");
    // The same bytes, written anew: Git must read them to say so.
    std::fs::write(&note, "# Original heading\n\nbody\n")?;
    let status = writfold(&kb.0, &["kb", "index", "status"])?;
    assert!(!status.contains("+dirty"), "{status}");
    let found = writfold(&kb.0, &["kb", "find", "Original"])?;
    assert!(found.contains("p/research/note.md"), "{found}");
    std::fs::write(&note, "# Changed heading\n\nbody\n")?;
    let status = writfold(&kb.0, &["kb", "index", "status"])?;
    assert!(status.contains("+dirty:1"), "{status}");
    let found = writfold(&kb.0, &["kb", "find", "Changed"])?;
    assert!(found.contains("p/research/note.md"), "{found}");
    assert!(!mark.exists(), "a filter ran");
    // The set-up is real: a plain status runs it.
    std::fs::write(&note, "# Original heading\n\nbody\n")?;
    run(&kb.0, "git", &["status", "--porcelain"]).ok();
    assert!(mark.exists(), "the filter was never one");
    Ok(())
}

#[test]
fn line_ends_git_converts_itself_leave_a_kb_file_unchanged() -> Result {
    let kb = kb("lines")?;
    run(&kb.0, "git", &["config", "core.autocrlf", "true"])?;
    let note = kb.0.join("p/research/note.md");
    std::fs::remove_file(&note)?;
    run(&kb.0, "git", &["checkout", "--", "p/research/note.md"])?;
    assert!(std::fs::read(&note)?.windows(2).any(|two| two == b"\r\n"));
    // Written anew, so Git compares the content and not the times alone.
    let bytes = std::fs::read(&note)?;
    std::fs::write(&note, bytes)?;
    let status = writfold(&kb.0, &["kb", "index", "status"])?;
    assert!(!status.contains("+dirty"), "{status}");
    // A real change is still one.
    std::fs::write(&note, "# Changed heading\r\n")?;
    let status = writfold(&kb.0, &["kb", "index", "status"])?;
    assert!(status.contains("+dirty:1"), "{status}");
    Ok(())
}

#[test]
fn a_copied_kb_is_said_to_be_stale_until_one_command() -> Result {
    let kb = kb("copied")?;
    let status = writfold(&kb.0, &["kb", "index", "status"])?;
    assert!(!status.contains("git-stat"), "{status}");
    let copy = Kb(kb.0.with_extension("copy"));
    let _ = std::fs::remove_dir_all(&copy.0);
    let (from, to) = (kb.0.display().to_string(), copy.0.display().to_string());
    run(&kb.0, "cp", &["-a", &from, &to])?;
    let status = writfold(&copy.0, &["kb", "index", "status"])?;
    assert!(status.contains("git-stat: stale"), "{status}");
    assert!(status.contains("git update-index -q --refresh"), "{status}");
    run(&copy.0, "git", &["update-index", "-q", "--refresh"])?;
    let status = writfold(&copy.0, &["kb", "index", "status"])?;
    assert!(!status.contains("git-stat"), "{status}");
    Ok(())
}
