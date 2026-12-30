//! Run the published crawl-store recipe (#414, #1621) against the foreign
//! second writer, plus end-to-end #1621 acceptance checks: 10,000-row
//! `check.json` < 1 KiB, crawl-inside-gate -> unknown, and store move -> stale.
mod own_home;
use std::path::Path;

fn sha256_file(path: &Path) -> Result<String> {
    let out = crate::own_home::command("sha256sum").arg(path).output()?;
    if !out.status.success() {
        return Err("sha256sum failed".into());
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .split_whitespace()
        .next()
        .ok_or("no digest")?
        .to_owned())
}

#[path = "scratch/mod.rs"]
mod scratch;
use scratch::Dir;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

fn writfold(cwd: &Path, repos: &Path, args: &[&str]) -> Result<(i32, String)> {
    let out = crate::own_home::command(env!("CARGO_BIN_EXE_writfold"))
        .current_dir(cwd)
        .env("WRITFOLD_KB_REPOS", repos)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env_remove("WRITFOLD_KB")
        .env_remove("WRITFOLD_SESSION")
        .args(args)
        .output()?;
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    Ok((out.status.code().unwrap_or(-1), text))
}

fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let out = crate::own_home::command("git")
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.invalid")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.invalid")
        .args(args)
        .output()?;
    if !out.status.success() {
        return Err(format!("git {args:?}: {}", String::from_utf8_lossy(&out.stderr)).into());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

fn rehearse() -> Result<String> {
    let scratch = Dir::new("crawl-store")?;
    let dir = scratch.join("run");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let bin = Path::new(env!("CARGO_BIN_EXE_writfold"))
        .parent()
        .ok_or("no binary directory")?;
    let out = crate::own_home::command("sh")
        .arg(root.join("docs/guide/recipes/crawl-store.sh"))
        .arg(&dir)
        .env(
            "PATH",
            format!("{}:{}", bin.display(), std::env::var("PATH")?),
        )
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()?;
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{text}");
    Ok(text)
}

#[test]
fn a_fresh_crawl_store_pin_does_not_revive_an_expired_source() -> Result {
    let text = rehearse()?;
    let section = |title: &str| {
        text.split("\n## ")
            .find(|s| s.starts_with(title))
            .unwrap_or_default()
    };
    let checks = section("checks kept");
    for (code, mode, expected, handin) in [
        (1, "finding", "[failed] mechanical fail", "violated"),
        (
            2,
            "incomplete",
            "[unknown] mechanical unknown",
            "incomplete",
        ),
        (3, "unsound", "[failed] mechanical fail", "error"),
        (0, "ok", "[satisfied] mechanical pass", "whole"),
    ] {
        let got = section(&format!("hand-in exit {code} ({mode})"));
        assert!(
            got.contains(&format!("{expected} exit={code}")),
            "hand-in {mode} exit {code}: expected {expected}\n{got}"
        );
        assert!(
            checks.contains(&format!("\"handin\": \"{handin}\"")),
            "check.json missing handin={handin}:\n{checks}"
        );
    }
    assert!(checks.contains("\"schema\": \"writfold-crawl-check/1\""));
    let edited = section("only the owed list changed");
    assert!(edited.contains("sources-crawled [stale]"), "{edited}");
    let moved = section("after reorganising");
    assert!(
        moved.contains("2 of 2 checked citation(s) found fresh"),
        "{moved}"
    );
    let aged = section("an expired source");
    assert!(
        aged.contains("web:https://example.invalid/limits [expired]"),
        "{aged}"
    );
    assert!(
        aged.contains("found fresh: code:crawl-store:crawl/blobs/"),
        "{aged}"
    );
    assert!(aged.contains("checked=2 stale=1 unverifiable=0"), "{aged}");
    let lost = section("delete the only branch");
    assert!(
        lost.contains("[gone]") && lost.contains("reached by no ref"),
        "{lost}"
    );
    Ok(())
}

fn init_pushed_crawl_store(repos: &Path) -> Result<(std::path::PathBuf, std::path::PathBuf)> {
    let origin = repos.join("origin-store.git");
    let store = repos.join("crawl-store");
    std::fs::create_dir_all(repos)?;
    git(repos, &["init", "-q", "--bare", "origin-store.git"])?;
    git(repos, &["clone", "-q", "origin-store.git", "crawl-store"])?;
    git(&store, &["checkout", "-q", "-b", "main"])?;
    std::fs::write(store.join(".gitattributes"), "* -text -filter\n")?;
    let body = b"Limit: 40\n";
    std::fs::create_dir_all(store.join("crawl/snapshots/a"))?;
    std::fs::create_dir_all(store.join("crawl/reports"))?;
    let body_path = store.join("crawl/snapshots/a/body.txt");
    std::fs::write(&body_path, body)?;
    let sha = sha256_file(&body_path)?;
    let now = "2026-12-26T09:00:00Z";
    std::fs::write(
        store.join("crawl/snapshots/a/body.txt.snapshot.json"),
        format!(
            "{{\"schema\":\"writfold-snapshot/1\",\"file\":\"body.txt\",\"sha256\":\"{sha}\",\"bytes\":{},\"source\":\"web\",\"locator\":\"https://example.org/a\",\"status\":\"ok\",\"taken\":\"{now}\",\"by\":\"stand-in 0.1\"}}\n",
            body.len()
        ),
    )?;
    std::fs::write(
        store.join("crawl/reports/20261226T090000Z-r1.json"),
        format!(
            "{{\"schema\":\"writfold-crawl-report/2\",\"by\":\"stand-in 0.1\",\"started\":\"{now}\",\"ended\":\"{now}\",\"stop\":\"done\",\"claimed\":\"whole\",\"outcomes\":[{{\"source\":\"web\",\"locator\":\"https://example.org/a\",\"outcome\":\"kept\",\"file\":\"snapshots/a/body.txt\",\"sha256\":\"{sha}\",\"seen\":\"{now}\"}}],\"left\":[],\"findings\":[]}}\n"
        ),
    )?;
    git(&store, &["add", "-A"])?;
    git(&store, &["commit", "-qm", "crawl"])?;
    git(&store, &["push", "-q", "origin", "main"])?;
    git(&store, &["remote", "set-head", "origin", "main"])?;
    Ok((origin, store))
}

#[test]
fn crawl_inside_gate_is_unknown_and_store_change_stales_the_check() -> Result {
    let scratch = Dir::new("crawl-gate-scope")?;
    let repos = scratch.join("repos");
    let (origin, store) = init_pushed_crawl_store(&repos)?;
    let kb = scratch.join("kb");
    std::fs::create_dir_all(&kb)?;
    git(&kb, &["init", "-q", "-b", "main"])?;
    assert_eq!(writfold(&kb, &repos, &["kb", "init"])?.0, 0);
    std::fs::create_dir_all(kb.join(".writfold/stores"))?;
    std::fs::create_dir_all(kb.join(".writfold/gates"))?;
    std::fs::write(
        kb.join(".writfold/stores/crawl-store.toml"),
        format!(
            "schema = \"writfold-store/1\"\nname = \"crawl-store\"\nurl = \"{}\"\nrole = \"attached\"\nfreshness = \"pinned\"\n",
            origin.display()
        ),
    )?;
    std::fs::write(
        kb.join(".writfold/gates/crawl.owed"),
        "web https://example.org/a\n",
    )?;
    let bin = env!("CARGO_BIN_EXE_writfold");
    std::fs::write(
        kb.join(".writfold/gates/sources-crawled.toml"),
        format!(
            "schema = \"writfold-gate/1\"\nid = \"sources-crawled\"\nversion = 1\nclass = \"mechanical\"\nargv = [\"{bin}\", \"kb\", \"snapshots\", \"check\", \"--store\", \"crawl-store\", \"--report-newest\", \"crawl/reports\", \"--owed\", \"{{gate}}/crawl.owed\", \"--in\", \"crawl\", \"--out\", \"{{artifacts}}/check.json\"]\ntimeout_seconds = 120\nscope = [\".writfold/stores/crawl-store.toml\", \"repo:crawl-store/crawl/**\"]\ninputs = [\"crawl.owed\"]\nunknown_exit = [2]\nretain = [\"check.json\"]\n"
        ),
    )?;
    std::fs::write(
        kb.join(".writfold/gates/crawl-inside.sh"),
        format!(
            "#!/bin/sh\nset -eu\ns=\"{}\"\nsed 's/09:00:00Z/16:00:00Z/' \"$s/crawl/snapshots/a/body.txt.snapshot.json\" > \"$s/crawl/snapshots/a/body.txt.20261226T160000Z.snapshot.json\"\ngit -C \"$s\" add -A\ngit -C \"$s\" -c user.name=t -c user.email=t@e.invalid commit -qm confirm\ngit -C \"$s\" push -q origin main\nexec \"{bin}\" kb snapshots check --store crawl-store --report-newest crawl/reports --owed \"$1/crawl.owed\" --in crawl --out \"$2/check.json\"\n",
            store.display()
        ),
    )?;
    std::fs::write(
        kb.join(".writfold/gates/crawl-inside.toml"),
        "schema = \"writfold-gate/1\"\nid = \"crawl-inside\"\nversion = 1\nclass = \"mechanical\"\nargv = [\"sh\", \"{gate}/crawl-inside.sh\", \"{gate}\", \"{artifacts}\"]\ntimeout_seconds = 120\nscope = [\".writfold/stores/crawl-store.toml\", \"repo:crawl-store/crawl/**\"]\ninputs = [\"crawl.owed\"]\nunknown_exit = [2]\nretain = [\"check.json\"]\n",
    )?;
    git(&kb, &["add", "-A"])?;
    git(&kb, &["commit", "-qm", "init"])?;
    let start = [
        "kb",
        "checkpoint",
        "--new-run",
        "--project",
        "demo",
        "--task",
        "crawl",
        "--note",
        "start",
    ];
    assert_eq!(writfold(&kb, &repos, &start)?.0, 0);

    let (c1, t1) = writfold(&kb, &repos, &["kb", "gate", "run", "sources-crawled"])?;
    assert_eq!(c1, 0, "{t1}");
    assert!(
        t1.contains("gate sources-crawled [satisfied] mechanical pass"),
        "{t1}"
    );
    let (_, t2) = writfold(&kb, &repos, &["kb", "gate", "run", "crawl-inside"])?;
    assert!(
        t2.contains("mechanical unknown"),
        "crawl inside gate must be unknown:\n{t2}"
    );
    let (_, t3) = writfold(&kb, &repos, &["kb", "gate", "status"])?;
    assert!(t3.contains("gate sources-crawled [stale]"), "{t3}");
    let (c4, t4) = writfold(&kb, &repos, &["kb", "gate", "run", "sources-crawled"])?;
    assert_eq!(c4, 0, "{t4}");
    assert!(
        t4.contains("gate sources-crawled [satisfied] mechanical pass"),
        "{t4}"
    );
    Ok(())
}

fn init_bulk_store(store: &Path) -> Result<String> {
    std::fs::create_dir_all(store)?;
    git(store, &["init", "-q", "-b", "main"])?;
    git(
        store,
        &[
            "remote",
            "add",
            "origin",
            "git@example.org:team/big-store.git",
        ],
    )?;
    std::fs::write(store.join(".gitattributes"), "* -text -filter\n")?;
    let body = b"hello\n";
    let now = "2026-12-26T09:00:00Z";
    std::fs::create_dir_all(store.join("crawl/blobs"))?;
    std::fs::create_dir_all(store.join("crawl/reports"))?;
    let body_path = store.join("crawl/blobs/shared.txt");
    std::fs::write(&body_path, body)?;
    let sha = sha256_file(&body_path)?;
    std::fs::write(
        store.join("crawl/blobs/shared.txt.snapshot.json"),
        format!(
            "{{\"schema\":\"writfold-snapshot/1\",\"file\":\"shared.txt\",\"sha256\":\"{sha}\",\"bytes\":{},\"source\":\"ticket\",\"locator\":\"TCK-0\",\"status\":\"ok\",\"taken\":\"{now}\",\"by\":\"bulk 1.0\"}}\n",
            body.len()
        ),
    )?;
    let mut owed = String::with_capacity(160_000);
    let mut outcomes = String::with_capacity(900_000);
    owed.push_str("ticket TCK-0\n");
    outcomes.push_str(&format!(
        "{{\"source\":\"ticket\",\"locator\":\"TCK-0\",\"outcome\":\"kept\",\"file\":\"blobs/shared.txt\",\"sha256\":\"{sha}\",\"seen\":\"{now}\"}}"
    ));
    for i in 1..10_000 {
        owed.push_str(&format!("ticket TCK-{i}\n"));
        outcomes.push_str(&format!(
            ",{{\"source\":\"ticket\",\"locator\":\"TCK-{i}\",\"outcome\":\"withheld\",\"sha256\":\"{sha}\",\"seen\":\"{now}\",\"reason\":\"cap\"}}"
        ));
    }
    let report = format!(
        "{{\"schema\":\"writfold-crawl-report/2\",\"by\":\"bulk 1.0\",\"started\":\"{now}\",\"ended\":\"{now}\",\"stop\":\"done\",\"claimed\":\"whole\",\"outcomes\":[{outcomes}],\"left\":[],\"findings\":[]}}\n"
    );
    std::fs::write(
        store.join("crawl/reports/20261226T090000Z-bulk.json"),
        report,
    )?;
    git(store, &["add", "-A"])?;
    git(store, &["commit", "-qm", "bulk"])?;
    Ok(owed)
}

#[test]
fn ten_thousand_row_report_produces_check_json_under_one_kib_and_exits_zero() -> Result {
    let scratch = Dir::new("crawl-10k")?;
    let repos = scratch.join("repos");
    let owed = init_bulk_store(&repos.join("big-store"))?;
    let kb = scratch.join("kb");
    std::fs::create_dir_all(&kb)?;
    git(&kb, &["init", "-q", "-b", "main"])?;
    assert_eq!(writfold(&kb, &repos, &["kb", "init"])?.0, 0);
    std::fs::create_dir_all(kb.join(".writfold/stores"))?;
    std::fs::write(
        kb.join(".writfold/stores/big-store.toml"),
        "schema = \"writfold-store/1\"\nname = \"big-store\"\nurl = \"git@example.org:team/big-store.git\"\nrole = \"attached\"\nfreshness = \"pinned\"\n",
    )?;
    let owed_path = scratch.join("bulk.owed");
    let out_path = scratch.join("check.json");
    std::fs::write(&owed_path, &owed)?;
    let args = [
        "kb",
        "snapshots",
        "check",
        "--store",
        "big-store",
        "--report-newest",
        "crawl/reports",
        "--owed",
        &owed_path.to_string_lossy(),
        "--in",
        "crawl",
        "--allow-withheld",
        "--out",
        &out_path.to_string_lossy(),
    ];
    let (code, text) = writfold(&kb, &repos, &args)?;
    assert_eq!(code, 0, "pagination must not turn exit 0 into 2:\n{text}");
    assert!(text.contains("owed=10000 answered=10000"), "{text}");
    let bytes = std::fs::read(&out_path)?;
    assert!(
        bytes.len() < 1024,
        "check.json must stay under 1 KiB (got {} bytes)",
        bytes.len()
    );
    let parsed: serde_json::Value = serde_json::from_slice(&bytes)?;
    assert_eq!(parsed["schema"], "writfold-crawl-check/1");
    assert_eq!(parsed["owed"], 10_000);
    assert_eq!(parsed["answered"], 10_000);
    assert_eq!(parsed["withheld"], 9_999);
    assert_eq!(parsed["handin"], "whole");
    Ok(())
}
