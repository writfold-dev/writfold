//! The link-check recipe (#395), `docs/guide/recipes/links-check.sh` and its
//! gate definition `links-check.toml`: a good draft exits 0, a dead link,
//! a wrong anchor and a line range past the end of a pinned file exit 1,
//! and a link nobody checked exits 3, which the definition lists in
//! `unknown_exit`, so a delivery check reads it `unknown`, never a pass.
mod own_home;
use std::fs;
use std::path::{Path, PathBuf};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

const WRITFOLD: &str = env!("CARGO_BIN_EXE_writfold");
const RUN: &str = "run-20261101T090000Z-a1b2c3";
const URL: &str = "https://github.com/acme/widgets";

struct Repo {
    dir: PathBuf,
    sha: String,
}

impl Drop for Repo {
    fn drop(&mut self) {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "best-effort cleanup of a temp dir"
        )]
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn recipes() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/guide/recipes")
}

fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let out = crate::own_home::command("git")
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.invalid")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.invalid")
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .output()?;
    if !out.status.success() {
        return Err(format!("git {args:?} failed").into());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

/// A repository holding `docs/guide.md` (three lines, two headings), committed.
fn repo(name: &str) -> Result<Repo> {
    let dir = std::env::temp_dir().join(format!("writfold-links-{name}-{}", std::process::id()));
    #[expect(
        clippy::let_underscore_must_use,
        reason = "a leftover from an earlier run may not exist"
    )]
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("docs"))?;
    fs::create_dir_all(dir.join("home"))?;
    fs::write(
        dir.join("docs/guide.md"),
        "# The Guide: start here!\n\n## Step_1 and more\n",
    )?;
    git(&dir, &["init", "-q"])?;
    git(&dir, &["add", "-A"])?;
    git(&dir, &["commit", "-q", "-m", "docs"])?;
    let sha = git(&dir, &["rev-parse", "HEAD"])?;
    Ok(Repo { dir, sha })
}

/// Run the recipe on `draft` in the repository: (exit code, stdout).
fn check(r: &Repo, draft: &str, env: &[(&str, &str)]) -> Result<(i32, String)> {
    let file = r.dir.join("draft.md");
    fs::write(&file, draft)?;
    let out = crate::own_home::command("sh")
        .arg(recipes().join("links-check.sh"))
        .arg(&file)
        .current_dir(&r.dir)
        .env("LINKS_REPO_URL", URL)
        .env_remove("LINKS_CHECKER")
        .env_remove("LINKS_ROOT")
        .envs(env.iter().copied())
        .output()?;
    let code = out.status.code().ok_or("killed by a signal")?;
    Ok((code, String::from_utf8_lossy(&out.stdout).into_owned()))
}

#[test]
fn a_good_draft_exits_zero() -> Result {
    let r = repo("good")?;
    let draft = format!(
        "See [guide](docs/guide.md), [its start](docs/guide.md#the-guide-start-here),\n[a step](/docs/guide.md#step_1-and-more), [lines](docs/guide.md#L1-L3)\nand [pinned]({URL}/blob/{}/docs/guide.md#L2-L3).\n\n```\n[inside a fence](nowhere.md)\n```\n",
        r.sha
    );
    let (code, text) = check(&r, &draft, &[])?;
    assert_eq!((code, text.as_str()), (0, ""), "{text}");
    Ok(())
}

#[test]
fn a_dead_relative_link_exits_one_and_names_its_line() -> Result {
    let r = repo("dead")?;
    let (code, text) = check(&r, "fine\n\nbut [gone](docs/missing.md) here\n", &[])?;
    assert_eq!(code, 1, "{text}");
    assert!(text.starts_with("3: dead link docs/missing.md"), "{text}");
    Ok(())
}

#[test]
fn a_wrong_anchor_exits_one() -> Result {
    let r = repo("anchor")?;
    let (code, text) = check(
        &r,
        "[x](docs/guide.md#the-guide)\n[y](#nothing-here)\n",
        &[],
    )?;
    assert_eq!(code, 1, "{text}");
    assert!(
        text.contains("1: dead link docs/guide.md#the-guide"),
        "{text}"
    );
    assert!(text.contains("2: dead link #nothing-here"), "{text}");
    Ok(())
}

#[test]
fn a_line_range_past_the_end_at_a_pinned_commit_exits_one() -> Result {
    let r = repo("range")?;
    // The file has three lines now, and more lines later: the pin decides.
    fs::write(r.dir.join("docs/guide.md"), "1\n2\n3\n4\n5\n6\n")?;
    let draft = format!("[far]({URL}/blob/{}/docs/guide.md#L2-L6)\n", r.sha);
    let (code, text) = check(&r, &draft, &[])?;
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("has 3 lines at"), "{text}");
    let draft = format!("[gone]({URL}/blob/{}/docs/other.md)\n", r.sha);
    assert_eq!(check(&r, &draft, &[])?.0, 1);
    Ok(())
}

#[test]
fn an_absolute_url_nobody_checked_is_unknown_never_a_pass() -> Result {
    let r = repo("unknown")?;
    let draft = "[ext](https://example.org/a) and [ok](docs/guide.md)\n";
    let (code, text) = check(&r, draft, &[])?;
    assert_eq!(code, 3, "{text}");
    assert!(text.contains("1 link(s) not checked"), "{text}");
    let both = format!("{draft}[gone](nope.md)\n");
    assert_eq!(check(&r, &both, &[])?.0, 1, "a dead link wins over unknown");
    Ok(())
}

#[test]
fn a_checker_decides_the_absolute_urls() -> Result {
    let r = repo("checker")?;
    let stub = |name: &str, body: &str| -> Result<String> {
        let path = r.dir.join(name);
        fs::write(&path, body)?;
        fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
        Ok(path.display().to_string())
    };
    let good = stub("good.sh", "#!/bin/sh\nexit 0\n")?;
    let bad = stub(
        "bad.sh",
        "#!/bin/sh\n[ \"$1\" != https://example.org/dead ]\n",
    )?;
    let draft = "[ext](https://example.org/a)\n";
    assert_eq!(check(&r, draft, &[("LINKS_CHECKER", &good)])?.0, 0);
    let (code, text) = check(
        &r,
        "[a](https://example.org/a)\n[b](https://example.org/dead)\n",
        &[("LINKS_CHECKER", &bad)],
    )?;
    assert_eq!(code, 1, "{text}");
    assert!(
        text.starts_with("2: dead link https://example.org/dead"),
        "{text}"
    );
    Ok(())
}

/// The real binary: the recipe's own definition and script as a mode's gate.
fn writfold(r: &Repo, args: &[&str]) -> Result<String> {
    let out = crate::own_home::command(WRITFOLD)
        .args(args)
        .current_dir(&r.dir)
        .env("HOME", r.dir.join("home"))
        .env_remove("WRITFOLD_KB")
        .env_remove("LINKS_CHECKER")
        .env_remove("LINKS_REPO_URL")
        .output()?;
    Ok(String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr))
}

fn deliver(r: &Repo, draft: &str) -> Result<String> {
    fs::write(r.dir.join("post.md"), draft)?;
    let dir = r.dir.join(format!("runs/{RUN}/deliveries"));
    let ids = || -> Result<Vec<String>> {
        let Ok(entries) = fs::read_dir(&dir) else {
            return Ok(Vec::new());
        };
        let names = entries.map(|e| e.map(|e| e.file_name().to_string_lossy().into_owned()));
        Ok(names.collect::<std::io::Result<_>>()?)
    };
    let before = ids()?;
    let prepare = ["kb", "deliver", "prepare", "--mode", "post", "--run", RUN];
    writfold(r, &[&prepare[..], &["--from", "post.md"]].concat())?;
    let id = ids()?
        .into_iter()
        .find(|i| !before.contains(i))
        .ok_or("no new candidate")?;
    writfold(r, &["kb", "deliver", "check", &id, "--run", RUN])
}

#[test]
fn the_definition_makes_an_unchecked_link_unknown_through_the_binary() -> Result {
    let r = repo("deliver")?;
    let gates = r.dir.join(".writfold/gates");
    fs::create_dir_all(&gates)?;
    fs::create_dir_all(r.dir.join(".writfold/deliveries"))?;
    fs::create_dir_all(r.dir.join("inventory/assets"))?;
    fs::write(
        r.dir.join("inventory/assets/demo.json"),
        "{\"id\": \"demo\", \"kind\": \"service\", \"name\": \"Demo\"}\n",
    )?;
    for name in ["links-check.sh", "links-check.toml"] {
        fs::copy(recipes().join(name), gates.join(name))?;
    }
    fs::write(
        r.dir.join(".writfold/deliveries/post.toml"),
        "schema = \"writfold-delivery-mode/1\"\nmode = \"post\"\ngates = [\"links-check\"]\n",
    )?;
    fs::create_dir_all(r.dir.join(format!("runs/{RUN}")))?;
    fs::write(
        r.dir.join(format!("runs/{RUN}/manifest.json")),
        format!(
            "{{\"run_id\": \"{RUN}\", \"task\": \"t\", \"project\": \"p\", \"mode\": \"authoring\", \"created\": \"2026-11-01T09:00:00Z\", \"state\": \"open\"}}\n"
        ),
    )?;
    git(&r.dir, &["add", "-A"])?;
    git(&r.dir, &["commit", "-q", "-m", "gate"])?;
    let state = |text: &str| -> String {
        text.lines()
            .find_map(|l| l.strip_prefix("  check: links-check ["))
            .and_then(|rest| rest.split(']').next())
            .unwrap_or("absent")
            .to_owned()
    };
    let unknown = deliver(
        &r,
        "See [docs](docs/guide.md) and [web](https://example.org/x).\n",
    )?;
    assert_eq!(state(&unknown), "unknown", "{unknown}");
    let dead = deliver(&r, "See [docs](docs/none.md).\n")?;
    assert_eq!(state(&dead), "failed", "{dead}");
    let good = deliver(&r, "See [docs](docs/guide.md#the-guide-start-here).\n")?;
    assert_eq!(state(&good), "satisfied", "{good}");
    Ok(())
}
