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
const KIND: &str = "kind service \"A service\" {\n  lifecycle svc\n}\n";
const LIFE: &str = "lifecycle svc {\n  starts planned\n  planned -> active\n  active -> retired\n  final retired\n}\n";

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
    let clean = kb("clean", &[("service.vocab", KIND), ("svc.vocab", LIFE)])?;
    assert_eq!(check(&clean.0)?.1, "yes");
    let orphan = "kind service is workload \"A service\" { }\n";
    let faulty = kb("faulty", &[("service.vocab", orphan)])?;
    assert_eq!(check(&faulty.0)?.1, "no");
    Ok(())
}

#[test]
fn a_vocabulary_that_did_not_read_is_never_well_formed() -> Result {
    let queue = KIND.replace("service", "queue");
    let cut = &queue[..queue.len() / 2];
    let base = [("service.vocab", KIND), ("svc.vocab", LIFE)];
    let cases = [
        ("cut", cut),
        ("malformed", "kind = = [\n"),
        ("binary", "\u{0}\u{1}\u{2}"),
    ];
    for (name, text) in cases {
        let mut files = base.to_vec();
        files.push(("queue.vocab", text));
        let k = kb(name, &files)?;
        let (exit, word) = check(&k.0)?;
        assert_eq!(word, "unknown", "{name}: nothing found, and not read whole");
        assert_eq!(exit, 3, "{name}: a declaration that does not read refuses");
    }
    // A declaration that names the unread file is never well formed either,
    // and hiding that file never flips well_formed to "no" (#1660).
    let k = kb(
        "named",
        &[("service.vocab", KIND), ("svc.vocab", "lifecycle = [\n")],
    )?;
    let (exit, word) = check(&k.0)?;
    assert_eq!((exit, word.as_str()), (3, "unknown"));
    Ok(())
}

#[test]
fn a_directory_that_cannot_be_listed_is_never_well_formed() -> Result {
    let k = kb("unlisted", &[("svc.vocab", LIFE)])?;
    // A namespace subdirectory that cannot be listed (chmod 000).
    let bad_dir = k.0.join(".writfold/vocabulary/sub");
    fs::create_dir_all(&bad_dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&bad_dir, fs::Permissions::from_mode(0o000))?;
    }
    let res = check(&k.0);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&bad_dir, fs::Permissions::from_mode(0o755));
    }
    let (exit, word) = res?;
    assert_ne!(word, "yes");
    assert_ne!(exit, 0);
    Ok(())
}
