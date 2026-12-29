//! A vocabulary that did not read is never a well-formed empty one
//! (#336, RFC 2026-12-02-vocabulary-assurance-boundary,
//! `normalization_not_empty_success`), through the real binary: `kb vocab
//! check --json` carries the proved verdict as `well_formed` in its
//! trailer, and a malformed file, a file cut short and a directory that
//! cannot be listed each leave it `unknown`, never `yes`, while the
//! readers' fault is reported. A clean vocabulary is `yes`; one with a
//! fault between files is `no`.
mod own_home;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

type Result<T = (), E = Box<dyn std::error::Error>> = std::result::Result<T, E>;
const WRITFOLD: &str = env!("CARGO_BIN_EXE_writfold");
const KIND: &str = "schema = \"writfold-asset-kind/1\"\nkind = \"service\"\ndescription = \"A service\"\nlifecycle = \"svc\"\n";
const LIFE: &str = "schema = \"writfold-lifecycle/1\"\nlifecycle = \"svc\"\nstates = [\"planned\", \"active\", \"retired\"]\nedges = [\"planned -> active\", \"active -> retired\"]\nfinal = [\"retired\"]\n";

struct Kb(PathBuf);

impl Drop for Kb {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn kb(name: &str, files: &[(&str, &str)]) -> Result<Kb> {
    let root = std::env::temp_dir().join(format!(
        "writfold-vocab-unread-{}-{name}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("inventory/assets"))?;
    for (path, text) in files {
        let file = root.join(".writfold/vocabulary").join(path);
        if let Some(dir) = file.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(&file, text)?;
    }
    Ok(Kb(root))
}

/// The exit code and the `well_formed` word of `kb vocab check --json`.
fn check(kb: &Path) -> Result<(i32, String)> {
    let out = crate::own_home::command(WRITFOLD)
        .args(["kb", "vocab", "check", "--json", "--kb"])
        .arg(kb)
        .env("WRITFOLD_KB", kb)
        .output()?;
    let doc: Value = serde_json::from_slice(&out.stdout)
        .map_err(|e| format!("{e}: {}", String::from_utf8_lossy(&out.stdout)))?;
    let word = doc["trailer"]["well_formed"]
        .as_str()
        .unwrap_or("")
        .to_owned();
    Ok((out.status.code().unwrap_or(-1), word))
}

#[test]
fn a_clean_vocabulary_is_well_formed_and_a_fault_is_not() -> Result {
    let clean = kb(
        "clean",
        &[("kinds/service.toml", KIND), ("lifecycles/svc.toml", LIFE)],
    )?;
    assert_eq!(check(&clean.0)?.1, "yes");
    let orphan = KIND.replace("lifecycle = \"svc\"", "is_a = \"workload\"");
    let faulty = kb("faulty", &[("kinds/service.toml", &orphan)])?;
    assert_eq!(check(&faulty.0)?.1, "no");
    Ok(())
}

#[test]
fn a_vocabulary_that_did_not_read_is_never_well_formed() -> Result {
    let queue = KIND.replace("service", "queue");
    let cut = &queue[..queue.len() / 2];
    let base = [("kinds/service.toml", KIND), ("lifecycles/svc.toml", LIFE)];
    let cases = [
        ("cut", cut),
        ("malformed", "schema = = [\n"),
        ("binary", "\u{0}\u{1}\u{2}"),
    ];
    for (name, text) in cases {
        let mut files = base.to_vec();
        files.push(("kinds/queue.toml", text));
        let k = kb(name, &files)?;
        let (exit, word) = check(&k.0)?;
        assert_eq!(word, "unknown", "{name}: nothing found, and not read whole");
        assert_eq!(exit, 3, "{name}: a declaration that does not read refuses");
    }
    // A declaration that names the unread file is never well formed either,
    // and hiding that file never flips well_formed to "no" (#1660).
    let k = kb(
        "named",
        &[
            ("kinds/service.toml", KIND),
            ("lifecycles/svc.toml", "x = [\n"),
        ],
    )?;
    let (exit, word) = check(&k.0)?;
    assert_eq!((exit, word.as_str()), (3, "unknown"));
    Ok(())
}

#[test]
fn a_directory_that_cannot_be_listed_is_never_well_formed() -> Result {
    let k = kb("unlisted", &[("lifecycles/svc.toml", LIFE)])?;
    // `kinds` is a file, not a directory: it cannot be listed.
    fs::write(k.0.join(".writfold/vocabulary/kinds"), "not a directory")?;
    let (exit, word) = check(&k.0)?;
    assert_ne!(word, "yes");
    assert_ne!(exit, 0);
    Ok(())
}
