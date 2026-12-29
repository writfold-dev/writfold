//! Query gate receipts pin the vocabulary declarations the query read (#1667).
//!
//! - Measured case in one repository: `fit:misfit --expect none` with
//!   `scope = ["inventory/**"]` passes, then `each_from = "one"` is added to
//!   `relations/owned-by.toml`; `gate status` reads `[stale]` naming
//!   `vocabulary changed: relations/owned-by.toml`.
//! - Across two repositories (KB repo + separate subject repo): editing the
//!   KB's `relations/owned-by.toml` without touching the subject repo makes
//!   `gate status --repo <subject>` read `[stale]` naming the file.
//! - A vocabulary file that becomes unreadable makes the receipt `[stale]`
//!   naming `vocabulary unreadable: relations/owned-by.toml`.
//! - A gate that reads no declarations keeps its receipt without any
//!   `"declarations"` field (byte-for-byte unchanged).
mod own_home;

#[path = "scratch/mod.rs"]
mod scratch;
use scratch::Dir;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const WRITFOLD: &str = env!("CARGO_BIN_EXE_writfold");

const SERVICE_KIND: &str =
    "schema = \"writfold-asset-kind/1\"\nkind = \"service\"\ndescription = \"A service\"\n";
const TEAM_KIND: &str =
    "schema = \"writfold-asset-kind/1\"\nkind = \"team\"\ndescription = \"A team\"\n";
const OWNED_BY: &str = "schema = \"writfold-relation/1\"\nrelation = \"owned-by\"\ndescription = \"Owner\"\nfrom = [\"service\"]\nto = [\"team\"]\n";

fn git(dir: &Path, args: &[&str]) -> Result {
    let out = own_home::command("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_AUTHOR_NAME", "test")
        .env("GIT_AUTHOR_EMAIL", "test@example.invalid")
        .env("GIT_COMMITTER_NAME", "test")
        .env("GIT_COMMITTER_EMAIL", "test@example.invalid")
        .output()?;
    if !out.status.success() {
        return Err(format!(
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        )
        .into());
    }
    Ok(())
}

fn wf(cwd: &Path, bin_dir: &Path, kb: &Path, args: &[&str]) -> Result<Output> {
    let path = format!(
        "{}:{}",
        bin_dir.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let out = own_home::command(WRITFOLD)
        .args(args)
        .current_dir(cwd)
        .env("PATH", path)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("WRITFOLD_KB", kb)
        .env_remove("WRITFOLD_SESSION")
        .env_remove("WRITFOLD_RECORD")
        .env_remove("WRITFOLD_GATE_DECLS")
        .output()?;
    Ok(out)
}

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn setup_kb(dir: &Path, bin_dir: &Path, gate_toml: &str) -> Result<String> {
    fs::create_dir_all(dir)?;
    git(dir, &["init", "-q", "-b", "main"])?;
    let init = wf(dir, bin_dir, dir, &["kb", "init"])?;
    assert!(init.status.success(), "{}", text(&init));
    let vocab = dir.join(".writfold/vocabulary");
    fs::create_dir_all(vocab.join("kinds"))?;
    fs::create_dir_all(vocab.join("relations"))?;
    fs::write(vocab.join("kinds/service.toml"), SERVICE_KIND)?;
    fs::write(vocab.join("kinds/team.toml"), TEAM_KIND)?;
    fs::write(vocab.join("relations/owned-by.toml"), OWNED_BY)?;
    fs::create_dir_all(dir.join(".writfold/gates"))?;
    fs::write(dir.join(".writfold/gates/fit.toml"), gate_toml)?;
    let add = wf(
        dir,
        bin_dir,
        dir,
        &[
            "kb",
            "record",
            "asset",
            "billing-api",
            "--kind",
            "service",
            "--name",
            "Billing API",
        ],
    )?;
    assert!(add.status.success(), "{}", text(&add));
    let cp = wf(
        dir,
        bin_dir,
        dir,
        &[
            "kb",
            "checkpoint",
            "--new-run",
            "--project",
            "demo",
            "--task",
            "Check declarations",
            "--note",
            "start",
        ],
    )?;
    assert!(cp.status.success(), "{}", text(&cp));
    git(dir, &["add", "-A"])?;
    git(dir, &["commit", "-qm", "init kb"])?;
    find_run_id(dir)
}

fn find_run_id(kb: &Path) -> Result<String> {
    for year in fs::read_dir(kb.join("runs"))? {
        let year = year?.path();
        if !year.is_dir() {
            continue;
        }
        for entry in fs::read_dir(&year)? {
            let path = entry?.path();
            if path.join("manifest.json").is_file()
                && let Some(name) = path.file_name().and_then(|n| n.to_str())
            {
                return Ok(name.to_owned());
            }
        }
    }
    Err("no run directory found".into())
}

fn latest_receipt(kb: &Path, gate_prefix: &str) -> Result<PathBuf> {
    let mut found = Vec::new();
    for year in fs::read_dir(kb.join("runs"))? {
        let year = year?.path();
        if !year.is_dir() {
            continue;
        }
        for run in fs::read_dir(&year)? {
            let gates = run?.path().join("gates");
            if !gates.is_dir() {
                continue;
            }
            for file in fs::read_dir(&gates)? {
                let path = file?.path();
                let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if name.starts_with(gate_prefix) && name.ends_with(".json") {
                    found.push(path);
                }
            }
        }
    }
    found.sort();
    found
        .pop()
        .ok_or_else(|| format!("no receipt matching {gate_prefix}").into())
}

fn bin_dir(scratch: &Dir) -> Result<PathBuf> {
    let bin = scratch.join("bin");
    fs::create_dir_all(&bin)?;
    std::os::unix::fs::symlink(WRITFOLD, bin.join("writfold"))?;
    Ok(bin)
}

#[test]
fn query_gate_goes_stale_when_vocabulary_changes_in_one_repo() -> Result {
    let scratch = Dir::new("query-gate-one-repo")?;
    let bin = bin_dir(&scratch)?;
    let kb = scratch.join("kb");
    let gate = concat!(
        "schema = \"writfold-gate/1\"\n",
        "id = \"fit\"\n",
        "version = 1\n",
        "class = \"mechanical\"\n",
        "timeout_seconds = 60\n",
        "argv = [\"writfold\", \"kb\", \"find\", \"--where\", \"fit:misfit\", \"--expect\", \"none\"]\n",
        "scope = [\"inventory/**\"]\n",
    );
    let run = setup_kb(&kb, &bin, gate)?;
    let pass = wf(&kb, &bin, &kb, &["kb", "gate", "run", "fit", "--run", &run])?;
    assert!(pass.status.success(), "{}", text(&pass));
    let before = wf(&kb, &bin, &kb, &["kb", "gate", "status", "--run", &run])?;
    assert!(before.status.success(), "{}", text(&before));
    assert!(text(&before).contains("[satisfied]"), "{}", text(&before));

    // Add each_from = "one" to relations/owned-by.toml without touching inventory/**.
    let rel = kb.join(".writfold/vocabulary/relations/owned-by.toml");
    fs::write(&rel, format!("{OWNED_BY}each_from = \"one\"\n"))?;
    let after = wf(&kb, &bin, &kb, &["kb", "gate", "status", "--run", &run])?;
    let shown = text(&after);
    assert!(!after.status.success(), "expected stale status:\n{shown}");
    assert!(shown.contains("[stale]"), "{shown}");
    assert!(
        shown.contains("why: vocabulary changed: relations/owned-by.toml"),
        "{shown}"
    );

    // Corrupting the declaration file makes the pin unreadable (never held).
    fs::write(&rel, "schema = = [\n")?;
    let unread = wf(&kb, &bin, &kb, &["kb", "gate", "status", "--run", &run])?;
    let shown_unread = text(&unread);
    assert!(!unread.status.success(), "{shown_unread}");
    assert!(shown_unread.contains("[stale]"), "{shown_unread}");
    assert!(
        shown_unread.contains("why: vocabulary unreadable: relations/owned-by.toml"),
        "{shown_unread}"
    );
    Ok(())
}

#[test]
fn query_gate_goes_stale_when_vocabulary_changes_across_two_repos() -> Result {
    let scratch = Dir::new("query-gate-two-repos")?;
    let bin = bin_dir(&scratch)?;
    let kb = scratch.join("kb");
    let svc = scratch.join("svc");
    fs::create_dir_all(svc.join("src"))?;
    git(&svc, &["init", "-q", "-b", "main"])?;
    fs::write(svc.join("src/app.txt"), "hello\n")?;
    git(&svc, &["add", "-A"])?;
    git(&svc, &["commit", "-qm", "init svc"])?;

    let gate = concat!(
        "schema = \"writfold-gate/1\"\n",
        "id = \"fit\"\n",
        "version = 1\n",
        "class = \"mechanical\"\n",
        "timeout_seconds = 60\n",
        "argv = [\"writfold\", \"kb\", \"find\", \"--where\", \"fit:misfit\", \"--expect\", \"none\"]\n",
        "scope = [\"src/**\"]\n",
    );
    let run = setup_kb(&kb, &bin, gate)?;
    let svc_s = svc.display().to_string();
    let pass = wf(
        &kb,
        &bin,
        &kb,
        &["kb", "gate", "run", "fit", "--run", &run, "--repo", &svc_s],
    )?;
    assert!(pass.status.success(), "{}", text(&pass));
    let before = wf(
        &kb,
        &bin,
        &kb,
        &["kb", "gate", "status", "--run", &run, "--repo", &svc_s],
    )?;
    assert!(before.status.success(), "{}", text(&before));
    assert!(text(&before).contains("[satisfied]"), "{}", text(&before));

    // Edit KB vocabulary; subject repo `svc` is completely untouched.
    let rel = kb.join(".writfold/vocabulary/relations/owned-by.toml");
    fs::write(&rel, format!("{OWNED_BY}each_from = \"one\"\n"))?;
    let after = wf(
        &kb,
        &bin,
        &kb,
        &["kb", "gate", "status", "--run", &run, "--repo", &svc_s],
    )?;
    let shown = text(&after);
    assert!(!after.status.success(), "expected stale status:\n{shown}");
    assert!(shown.contains("[stale]"), "{shown}");
    assert!(
        shown.contains("why: vocabulary changed: relations/owned-by.toml"),
        "{shown}"
    );
    Ok(())
}

#[test]
fn plain_gate_receipt_omits_declarations_field() -> Result {
    let scratch = Dir::new("query-gate-plain")?;
    let bin = bin_dir(&scratch)?;
    let kb = scratch.join("kb");
    let gate = concat!(
        "schema = \"writfold-gate/1\"\n",
        "id = \"plain\"\n",
        "version = 1\n",
        "class = \"mechanical\"\n",
        "timeout_seconds = 60\n",
        "argv = [\"true\"]\n",
        "scope = [\"inventory/**\"]\n",
    );
    let run = setup_kb(&kb, &bin, gate)?;
    let plain = kb.join(".writfold/gates/plain.toml");
    fs::rename(kb.join(".writfold/gates/fit.toml"), &plain)?;
    let out = wf(
        &kb,
        &bin,
        &kb,
        &["kb", "gate", "run", "plain", "--run", &run],
    )?;
    assert!(out.status.success(), "{}", text(&out));
    let receipt_path = latest_receipt(&kb, "plain-")?;
    let doc: Value = serde_json::from_str(&fs::read_to_string(&receipt_path)?)?;
    assert!(
        doc.get("declarations").is_none(),
        "plain gate receipt must omit declarations:\n{doc}"
    );
    Ok(())
}
