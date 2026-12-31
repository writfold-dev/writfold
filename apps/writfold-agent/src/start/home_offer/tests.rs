use super::*;
use std::process::Command;
use writfold_runtime::testdir::Dir;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn git(dir: &Path, args: &[&str]) -> TestResult {
    std::fs::create_dir_all(dir)?;
    let status = Command::new("git")
        .arg("-C")
        .arg(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .status()?;
    status.success().then_some(()).ok_or("git failed".into())
}

fn core(args: &[&str], at: &Path) -> writfold_app::kb::Outcome {
    writfold_app::kb::main(
        &args.iter().map(|a| (*a).to_owned()).collect::<Vec<_>>(),
        at.to_path_buf(),
    )
}

fn make_kb(top: &Path, projects: &[&str]) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let kb = top.join("kb");
    git(&kb, &["init", "-q"])?;
    let init = core(&["init", "."], &kb);
    if init.code != 0 {
        return Err(format!("kb init failed: {}", init.stderr).into());
    }
    for p in projects {
        let pdir = kb.join(p);
        std::fs::create_dir_all(&pdir)?;
        std::fs::write(
            pdir.join("STATUS.md"),
            format!(
                "---\nid: project:{p}\nkind: project\nstate: build\ntitle: {p} status\n---\n# {p}\n"
            ),
        )?;
    }
    let rebuild = core(&["index", "rebuild"], &kb);
    if rebuild.code != 0 {
        return Err(format!("kb index rebuild failed: {}", rebuild.stderr).into());
    }
    Ok(kb)
}

fn make_repo(top: &Path, name: &str, url: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let repo = top.join(name);
    git(&repo, &["init", "-q"])?;
    git(&repo, &["remote", "add", "upstream", url])?;
    Ok(repo)
}

/// Required 26 Dec 2026 acceptance test (#1063):
/// One KB with two projects; a first start in a repository no asset names,
/// with a run of the other project last made current on the clone (shared pointer):
/// nothing is asked, and no record is proposed.
#[test]
fn shared_pointer_run_of_other_project_in_two_project_kb_proposes_nothing() -> TestResult {
    let dir = Dir::new("home-offer-amendment")?;
    let kb = make_kb(dir.path(), &["alpha", "beta"])?;
    let repo = make_repo(
        dir.path(),
        "unhomed-repo",
        "https://example.invalid/o/unhomed",
    )?;
    let made = core(
        &[
            "checkpoint",
            "--new-run",
            "--project",
            "alpha",
            "--task",
            "work on alpha",
            "--note",
            "alpha note",
        ],
        &kb,
    );
    assert_eq!(made.code, 0, "{}", made.stderr);
    let run_id = made
        .stdout
        .split_whitespace()
        .find(|w| w.starts_with("run-"))
        .ok_or("no run id")?
        .to_owned();
    let state = kb.join(".git/writfold");
    if state.exists() {
        std::fs::remove_dir_all(&state)?;
    }
    writfold_kb::runs::set_current(&state, &run_id)?;
    let op = dir.path().join("op");
    let proposed = find(&kb, &repo, Some(&op));
    assert_eq!(
        proposed, None,
        "shared pointer must never propose recording an unhomed repo under another project"
    );
    Ok(())
}

/// Positive case (#1063): KB with one project offers to record the repo;
/// Yes writes byte-for-byte what the box showed; `kb brief` exits 0 for
/// the project; next start asks nothing.
#[test]
fn single_project_kb_offers_exact_bytes_and_yes_gives_repo_a_home() -> TestResult {
    let dir = Dir::new("home-offer-single")?;
    let kb = make_kb(dir.path(), &["alpha"])?;
    let repo = make_repo(dir.path(), "harbor", "https://example.invalid/org/harbor")?;
    let op = dir.path().join("op");
    let cand = find(&kb, &repo, Some(&op)).ok_or("expected candidate")?;
    assert_eq!(cand.project, "alpha");
    assert!(!cand.declined);
    assert!(
        cand.record_json
            .contains("\"locator\": \"https://example.invalid/org/harbor\"")
    );
    let msg = record(&cand)?;
    assert!(msg.contains(&cand.path), "{msg}");
    let written = std::fs::read_to_string(kb.join(&cand.path))?;
    assert_eq!(
        written, cand.record_json,
        "written file must match the exact JSON shown in the box byte for byte"
    );
    let brief = core(&["brief", "--kb", &kb.display().to_string()], &repo);
    assert_eq!(brief.code, 0, "{}{}", brief.stdout, brief.stderr);
    assert!(brief.stdout.contains("alpha"), "{}", brief.stdout);
    assert_eq!(find(&kb, &repo, Some(&op)), None);
    Ok(())
}

/// No writes nothing to the KB, remembers the decline, and `/status` keeps the command.
#[test]
fn declining_writes_nothing_and_does_not_ask_again() -> TestResult {
    let dir = Dir::new("home-offer-decline")?;
    let kb = make_kb(dir.path(), &["alpha"])?;
    let repo = make_repo(dir.path(), "harbor", "https://example.invalid/org/harbor")?;
    let op = dir.path().join("op");
    let cand = find(&kb, &repo, Some(&op)).ok_or("expected candidate")?;
    assert!(!cand.declined);
    decline(Some(&op), &kb, &repo)?;
    assert!(!kb.join(&cand.path).exists());
    let next = find(&kb, &repo, Some(&op)).ok_or("expected command info")?;
    assert!(next.declined, "next start must not ask again");
    assert!(next.command.contains("writfold kb record asset"));
    Ok(())
}

/// When a work tree explicitly has its own current run naming one project
/// in a multi-project KB, the offer is made for that project.
#[test]
fn work_tree_current_run_names_one_project_in_multi_project_kb() -> TestResult {
    let dir = Dir::new("home-offer-tree")?;
    let kb = make_kb(dir.path(), &["alpha", "beta"])?;
    let repo = make_repo(
        dir.path(),
        "harbor-b",
        "https://example.invalid/org/harbor-b",
    )?;
    let made = core(
        &[
            "checkpoint",
            "--new-run",
            "--project",
            "beta",
            "--task",
            "beta work",
            "--note",
            "note",
            "--kb",
            &kb.display().to_string(),
        ],
        &repo,
    );
    assert_eq!(made.code, 0, "{}{}", made.stdout, made.stderr);
    let op = dir.path().join("op");
    let cand = find(&kb, &repo, Some(&op)).ok_or("expected candidate for beta")?;
    assert_eq!(cand.project, "beta");
    Ok(())
}
