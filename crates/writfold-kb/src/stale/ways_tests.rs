//! One question per process against the batched and side-by-side reading
//! (#1212): the same verdicts, over merges, an unrelated branch, commits the
//! clone lacks, a rename, and shallow, blobless and tree-less clones.
use super::{Way, check_in};
use crate::session::Session;
use crate::stale::Cite;
use std::error::Error;
use std::path::Path;
use std::process::Command;
use writfold_runtime::testdir::Dir;

type TestResult<T = ()> = std::result::Result<T, Box<dyn Error>>;

fn git(dir: &Path, args: &[&str]) -> TestResult<String> {
    let out = Command::new("git")
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args([
            "-c",
            "init.defaultBranch=main",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
        .args(args)
        .output()?;
    if !out.status.success() {
        return Err(format!("git {args:?}: {}", String::from_utf8_lossy(&out.stderr)).into());
    }
    Ok(String::from_utf8(out.stdout)?.trim_end().to_owned())
}

fn commit(dir: &Path, path: &str, text: &str) -> TestResult<String> {
    std::fs::write(dir.join(path), text)?;
    git(dir, &["add", "-A"])?;
    git(dir, &["commit", "-q", "-m", path])?;
    git(dir, &["rev-parse", "HEAD"])
}

const BODY: &str = "one\ntwo\nthree\nfour\nfive\nsix\n";
const PATHS: [&str; 4] = ["a.txt", "b.txt", "c.txt", "never.txt"];

/// A history with a merge, a branch ahead of `main`, an unrelated branch and
/// a rename; the commits to cite, and one that nowhere exists.
fn history(dir: &Path) -> TestResult<Vec<String>> {
    std::fs::create_dir_all(dir)?;
    git(dir, &["init", "-q"])?;
    git(dir, &["config", "uploadpack.allowFilter", "true"])?;
    std::fs::write(dir.join("b.txt"), BODY)?;
    std::fs::write(dir.join("c.txt"), format!("{BODY}c\n"))?;
    let first = commit(dir, "a.txt", BODY)?;
    git(dir, &["checkout", "-q", "-b", "side"])?;
    let side = commit(dir, "b.txt", &format!("side\n{BODY}"))?;
    git(dir, &["checkout", "-q", "main"])?;
    let second = commit(dir, "a.txt", &format!("{BODY}more\n"))?;
    git(dir, &["merge", "-q", "--no-ff", "-m", "merge", "side"])?;
    let merge = git(dir, &["rev-parse", "HEAD"])?;
    git(dir, &["mv", "c.txt", "d.txt"])?;
    git(dir, &["commit", "-q", "-m", "rename"])?;
    git(dir, &["checkout", "-q", "-b", "future"])?;
    let future = commit(dir, "a.txt", "later\n")?;
    git(dir, &["checkout", "-q", "--orphan", "other"])?;
    let other = commit(dir, "a.txt", "unrelated\n")?;
    git(dir, &["checkout", "-q", "-f", "main"])?;
    // Held by no branch, only by the reflog.
    let dangling = commit(dir, "b.txt", "dangling\n")?;
    git(dir, &["reset", "-q", "--hard", "HEAD~1"])?;
    let short = first[..10].to_owned();
    let missing = "0123456789abcdef0123456789abcdef01234567".to_owned();
    Ok(vec![
        first, short, side, second, merge, future, other, dangling, missing,
    ])
}

fn cites(repos: &[&str], revs: &[String], source: &Path) -> TestResult<Vec<Cite>> {
    let mut out = Vec::new();
    let mut add = |cite: Cite| {
        let ord = u32::try_from(out.len()).unwrap_or(0);
        out.push(Cite { ord, ..cite });
    };
    for repo in repos {
        for rev in revs {
            for path in PATHS {
                let blob = git(source, &["rev-parse", &format!("{rev}:{path}")]).ok();
                for blob in [None, blob] {
                    add(Cite {
                        path: "page.md".into(),
                        kind: Some("code".into()),
                        repo: Some((*repo).to_owned()),
                        rev: Some(rev.clone()),
                        cpath: Some(path.to_owned()),
                        first: Some(2),
                        last: Some(3),
                        blob,
                        ..Cite::default()
                    });
                }
            }
            add(Cite {
                path: "page.md".into(),
                kind: Some("gate".into()),
                rev: Some(format!("{repo}@{rev}")),
                ..Cite::default()
            });
        }
    }
    Ok(out)
}

/// The clones of one history that the citations name, and the KB over them.
fn fixture(base: &Path) -> TestResult<(Vec<String>, [&'static str; 10])> {
    let origin = base.join("full");
    let mut revs = history(&origin)?;
    let url = format!("file://{}", origin.display());
    for (name, args) in [
        ("cloned", &[][..]),
        ("shallow", &["--depth=1"][..]),
        ("blobless", &["--filter=blob:none"][..]),
        ("treeless", &["--filter=tree:0"][..]),
    ] {
        let mut clone = vec!["clone", "-q"];
        clone.extend_from_slice(args);
        clone.extend_from_slice(&[&url, name]);
        git(base, &clone)?;
    }
    // A repository with no remote, whose HEAD is behind the cited commits.
    let behind = base.join("behind");
    std::fs::create_dir_all(&behind)?;
    git(&behind, &["init", "-q"])?;
    git(&behind, &["fetch", "-q", &url, "future"])?;
    git(&behind, &["reset", "-q", "--hard", &revs[0]])?;
    stores(base, &url, &mut revs)?;
    let kb = base.join("kb");
    std::fs::create_dir_all(base.join("empty"))?;
    git(&base.join("empty"), &["init", "-q"])?;
    let names = [
        "full", "cloned", "shallow", "blobless", "treeless", "behind", "empty", "nowhere", "kept",
        "thin",
    ];

    std::fs::create_dir_all(kb.join("inventory/assets"))?;
    git(&kb, &["init", "-q"])?;
    commit(&kb, "page.md", "# page\n")?;
    std::fs::create_dir_all(kb.join(".git/writfold"))?;
    let map: String = names[..7]
        .iter()
        .map(|name| format!("{name} {}\n", base.join(name).display()))
        .collect();
    std::fs::write(kb.join(".git/writfold/repos"), map)?;

    Ok((revs, names))
}

fn stores(base: &Path, url: &str, revs: &mut Vec<String>) -> TestResult {
    // Two attached stores (cited at their pins), one full and one partial,
    // each with a commit that only its reflog holds.
    let kb = base.join("kb");
    let stores = kb.join(".writfold/stores");
    std::fs::create_dir_all(&stores)?;
    for (name, args) in [("kept", &[][..]), ("thin", &["--filter=blob:none"][..])] {
        let from = base.join(format!("{name}-origin"));
        std::fs::create_dir_all(&from)?;
        git(
            &base,
            &["clone", "-q", "--mirror", url, &format!("{name}-origin")],
        )?;
        git(&from, &["config", "uploadpack.allowFilter", "true"])?;
        let from = format!("file://{}", from.display());
        let mut clone = vec!["clone", "-q"];
        clone.extend_from_slice(args);
        clone.extend_from_slice(&[&from, name]);
        git(base, &clone)?;
        let at = base.join(name);
        let dangling = commit(&at, "b.txt", &format!("only {name}\n"))?;
        git(&at, &["reset", "-q", "--hard", "HEAD~1"])?;
        revs.push(dangling);
        let text = format!(
            "schema = \"writfold-store/1\"\nname = \"{name}\"\nurl = \"{from}\"\nrole = \"attached\"\npaths = [\"{}\"]\n",
            at.display()
        );
        std::fs::write(stores.join(format!("{name}.toml")), text)?;
    }
    Ok(())
}

#[test]
fn batched_and_side_by_side_read_as_one_question_at_a_time() -> TestResult {
    let dir = Dir::new("ways")?;
    let base = std::fs::canonicalize(dir.path())?;
    let (revs, names) = fixture(&base)?;
    let (origin, kb) = (base.join("full"), base.join("kb"));
    let cites = cites(&names, &revs, &origin)?;
    let indices: Vec<usize> = (0..cites.len()).collect();
    let ws = crate::workspace::discover(Some(&kb), &kb)?;
    let tool = crate::workspace::GitTool::locate()?;
    let session = Session::open(&ws, Some(&tool), true, 1_794_355_200)?;
    let read = |together, at_once| -> TestResult<Vec<String>> {
        let way = Way { together, at_once };
        let found = check_in(&session, &cites, &indices, way)?;
        Ok(found
            .iter()
            .map(|(i, checked)| format!("{i} {checked:?}"))
            .collect())
    };
    let alone = read(false, 1)?;
    for (together, at_once) in [(true, 1), (true, 4), (false, 4)] {
        let found = read(together, at_once)?;
        assert_eq!(found.len(), alone.len());
        for (one, other) in alone.iter().zip(&found) {
            assert_eq!(one, other, "together={together} at_once={at_once}");
        }
    }
    let all = alone.join("\n");
    for said in [
        "Fresh",
        "Changed",
        "Gone",
        "d.txt",
        "target-behind",
        "repo-not-local",
        "path-not-followed",
        "history-not-local",
        "shallow clone",
        "reached by no ref",
    ] {
        assert!(all.contains(said), "{said}: {all}");
    }
    Ok(())
}
