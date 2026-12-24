//! How many Git processes one `kb stale` starts (#1212): at most three for
//! each cited repository, one more when a cited path is missing there, and no
//! more for citing more commits. One test, so the count is this run's own.
mod support;

use support::{TestResult, World, git, world};
use writfold_kb::Verb;
use writfold_runtime::git::commands_built;

/// The processes of `stale` over one page holding `text`.
fn processes(w: &World, text: &str) -> TestResult<(u64, String)> {
    std::fs::write(w.kb.join("lantern/probe.md"), text)?;
    git(&w.kb, &["add", "-A"])?;
    git(&w.kb, &["commit", "-q", "--allow-empty", "-m", "page"])?;
    let request = w.request(Verb::Stale {
        scope: Some("lantern/probe.md".into()),
        offline: false,
        cached: false,
    });
    let before = commands_built();
    let (said, _) = w.run(&request)?;
    Ok((commands_built() - before, said))
}

/// Three repositories of `commits` commits each, every commit cited for a
/// file that changed since and one that did not; the third repository's first
/// file is also renamed away.
fn page(w: &World, commits: usize) -> TestResult<String> {
    let mut text = String::from("# Probe\n");
    for (n, name) in ["one", "two", "three"].into_iter().enumerate() {
        let name = format!("{name}-{commits}");
        let dir = w.base.join(&name);
        std::fs::create_dir_all(&dir)?;
        git(&dir, &["init", "-q", "-b", "main"])?;
        std::fs::write(dir.join("kept.txt"), format!("{name}\nkept\n"))?;
        let mut revs = Vec::new();
        for at in 0..commits {
            std::fs::write(dir.join("turns.txt"), format!("{name}\n{at}\n"))?;
            git(&dir, &["add", "-A"])?;
            git(&dir, &["commit", "-q", "-m", "turn"])?;
            revs.push(git(&dir, &["rev-parse", "HEAD"])?);
        }
        std::fs::write(dir.join("turns.txt"), "now\n")?;
        if n == 2 {
            git(&dir, &["mv", "kept.txt", "moved.txt"])?;
        }
        git(&dir, &["commit", "-q", "-am", "now"])?;
        for rev in revs {
            for path in ["kept.txt", "turns.txt"] {
                let blob = git(&dir, &["rev-parse", &format!("{rev}:{path}")])?;
                text.push_str(&format!(
                    "\nSee ⟦cite kind=code repo={name} rev={rev} path={path} L=1-2 blob={blob}⟧.\n"
                ));
            }
        }
        let map = w.kb.join(".git/writfold/repos");
        let mut lines = std::fs::read_to_string(&map)?;
        lines.push_str(&format!("{name} {}\n", dir.display()));
        std::fs::write(&map, lines)?;
    }
    Ok(text)
}

#[test]
fn three_processes_a_repository_however_many_commits_are_cited() -> TestResult {
    let w = world(&[])?;
    processes(&w, "# Probe\n")?;
    // The second run of the same page: what the KB itself costs.
    let (session, _) = processes(&w, "# Probe\n\n")?;
    let (few, said) = processes(&w, &page(&w, 2)?)?;
    assert!(said.contains(" checked=12 "), "{said}");
    let (many, said) = processes(&w, &page(&w, 12)?)?;
    assert!(said.contains(" checked=72 "), "{said}");
    assert_eq!(few, many);
    assert!(
        few - session <= 3 * 3 + 1,
        "{few} processes, {session} of them without a citation"
    );
    eprintln!("session {session}, with three repositories {few}");
    Ok(())
}
