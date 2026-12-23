//! `writfold kb export` through the real binary (#489): each part's
//! `answer` is the bytes its verb prints alone with `--json`, beside that
//! verb's exit; a refused part keeps its place with its refusal; the
//! document's exit is the worst part's; and the whole document for the
//! `fixtures/kb/basic` run matches its golden (`WRITFOLD_BLESS=1` rewrites
//! it).
mod own_home;
use std::path::{Path, PathBuf};
use std::process::Command;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

const RUN: &str = "run-20261101T090000Z-a1b2c3";

struct Kb(PathBuf);

impl Drop for Kb {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Kb {
    fn root(&self) -> PathBuf {
        self.0.join("kb")
    }
}

fn copy(from: &Path, to: &Path) -> Result {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        match entry.file_type()?.is_dir() {
            true => copy(&entry.path(), &target)?,
            false => drop(std::fs::copy(entry.path(), &target)?),
        }
    }
    Ok(())
}

fn command(dir: &Path, program: &str) -> Command {
    let mut c = crate::own_home::command(program);
    c.current_dir(dir)
        .env("HOME", dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.invalid")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.invalid")
        .env("GIT_AUTHOR_DATE", "2026-11-01T00:00:00Z")
        .env("GIT_COMMITTER_DATE", "2026-11-01T00:00:00Z")
        .env_remove("WRITFOLD_KB")
        .env_remove("WRITFOLD_KB_REPOS")
        .env_remove("WRITFOLD_SESSION")
        .env_remove("CLAUDE_ENV_FILE");
    c
}

/// The basic fixture, committed at a fixed time in its own repository.
fn kb(name: &str) -> Result<Kb> {
    let dir = std::env::temp_dir().join(format!("writfold-export-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let kb = Kb(dir);
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/kb/basic");
    copy(&fixture, &kb.root())?;
    for args in [
        &["init", "-q"][..],
        &["add", "-A"],
        &["commit", "-qm", "fixture"],
    ] {
        let status = command(&kb.root(), "git").args(args).status()?;
        assert!(status.success(), "git {args:?}");
    }
    Ok(kb)
}

/// `writfold kb ARGS`: stdout and exit code.
fn writfold(kb: &Kb, args: &[&str]) -> Result<(String, i32)> {
    let out = command(&kb.root(), env!("CARGO_BIN_EXE_writfold"))
        .arg("kb")
        .args(args)
        .output()?;
    let code = out.status.code().unwrap_or(-1);
    Ok((String::from_utf8(out.stdout)?, code))
}

fn quoted(words: &[&str]) -> String {
    let words: Vec<String> = words.iter().map(|w| format!("\"{w}\"")).collect();
    words.join(",")
}

#[test]
fn each_part_is_its_verb_run_alone() -> Result {
    let kb = kb("parity")?;
    // The first read builds the index; after it every answer reads it fresh.
    writfold(&kb, &["export"])?;
    let (document, code) = writfold(&kb, &["export"])?;
    let verbs: [&[&str]; 8] = [
        &["runs", "--plan"],
        &["plan", "status", "--gates", "--run", RUN],
        &["gate", "status", "--run", RUN],
        &["timeline", RUN],
        &["resume", RUN],
        &["guard", "status"],
        &["stale", "--cached"],
        &["brief"],
    ];
    let mut worst = 0;
    for verb in verbs {
        let (alone, exit) = writfold(&kb, &[verb, &["--json"]].concat())?;
        let part = format!(
            "\"verb\":[{}],\"exit\":{exit},\"answer\":{},\"refusal\":null}}",
            quoted(verb),
            alone.trim_end()
        );
        assert!(document.contains(&part), "{verb:?} differs:\n{part}");
        let rank = |c: i32| [0, 2, 3, 1].iter().position(|r| *r == c);
        if rank(exit) > rank(worst) {
            worst = exit;
        }
    }
    assert!(document.starts_with("{\"schema\":\"writfold-export/2\","));
    assert!(document.contains(&format!(
        "\"selected\":{{\"run\":\"{RUN}\",\"project\":null}}"
    )));
    assert_eq!(code, worst);
    Ok(())
}

#[test]
fn a_refused_part_keeps_its_place() -> Result {
    let kb = kb("refused")?;
    let (document, code) = writfold(&kb, &["export", "--repo", "/nonexistent"])?;
    let value: serde_json::Value = serde_json::from_str(&document)?;
    let parts = value["parts"].as_array().ok_or("no parts")?;
    let names: Vec<&str> = parts.iter().filter_map(|p| p["name"].as_str()).collect();
    assert_eq!(
        names,
        [
            "runs", "plan", "gates", "timeline", "resume", "guards", "stale", "brief"
        ]
    );
    let gates = &parts[2];
    assert_eq!(gates["exit"], 3);
    assert!(gates["answer"].is_null());
    let refusal = gates["refusal"].as_str().ok_or("no refusal")?;
    assert!(refusal.contains("refused"), "{refusal}");
    // 3 (refused) is worse than the stale part's 2.
    assert_eq!(code, 3);
    Ok(())
}

#[test]
fn an_unknown_flag_is_a_usage_error() -> Result {
    let kb = kb("usage")?;
    for flag in ["--shapes", "--graph", "--manifest", "--watch"] {
        let (out, code) = writfold(&kb, &["export", flag])?;
        assert_eq!((out.as_str(), code), ("", 1), "{flag}");
    }
    Ok(())
}

#[test]
fn the_basic_run_matches_its_golden() -> Result {
    let kb = kb("golden")?;
    writfold(&kb, &["export"])?;
    let (document, code) = writfold(&kb, &["export"])?;
    // The KB's own path and the query digests that hash it vary by machine.
    let root = kb.root().display().to_string();
    let mut value: serde_json::Value = serde_json::from_str(&document.replace(&root, "$KB"))?;
    for part in value["parts"].as_array_mut().ok_or("no parts")? {
        if let Some(q) = part["answer"]["trailer"].get_mut("q") {
            *q = serde_json::Value::from("…");
        }
    }
    let shown = format!("{}\n", serde_json::to_string_pretty(&value)?);
    let golden = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/kb_export/basic.json");
    if std::env::var_os("WRITFOLD_BLESS").is_some() {
        std::fs::write(&golden, &shown)?;
    }
    assert_eq!(shown, std::fs::read_to_string(&golden)?);
    assert_eq!(code, 2);
    Ok(())
}
