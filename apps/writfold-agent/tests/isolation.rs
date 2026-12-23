//! No test writes into the operator's home (#1032): every program a test
//! starts gets its own HOME and XDG folders, from one helper for Rust
//! (`writfold_runtime::testdir::command`) and one for the terminal scripts
//! (`tests/own_home.py`). A test that starts one any other way fails here.
use std::path::{Path, PathBuf};

fn files(under: &Path, found: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(under)? {
        let path = entry?.path();
        if path.is_dir() {
            files(&path, found)?;
        } else {
            found.push(path);
        }
    }
    Ok(())
}

/// Why `path`, holding `text`, starts a program past the helpers.
fn past(path: &Path, text: &str) -> Option<&'static str> {
    let script = path.parent()?.ends_with("writfold-agent/tests");
    let name = path.file_name()?.to_str()?;
    match path.extension()?.to_str()? {
        // The helper itself, held byte for byte (checked below).
        "rs" if path.ends_with("own_home/mod.rs") => None,
        // Spelt in two halves so this file does not find itself.
        "rs" if text.contains(concat!("Command::", "new(")) => {
            Some("starts a program with no home of its own: use testdir::command")
        }
        "py" if script && name != "own_home.py" => {
            if text.contains("sys.argv[1") || text.contains("sys.argv[2") {
                Some("reads a binary's path itself: use own_home.binary")
            } else {
                (!text.contains("own_home.binary(")).then_some("does not import own_home")
            }
        }
        _ => None,
    }
}

#[test]
fn every_test_starts_a_program_with_its_own_home() -> std::io::Result<()> {
    let apps = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut found = Vec::new();
    for app in std::fs::read_dir(apps)? {
        let tests = app?.path().join("tests");
        if tests.is_dir() {
            files(&tests, &mut found)?;
        }
    }
    let wrong: Vec<String> = found
        .iter()
        .filter_map(|path| {
            let text = std::fs::read_to_string(path).ok()?;
            past(path, &text).map(|why| format!("{}: {why}", path.display()))
        })
        .collect();
    assert_eq!(wrong, Vec::<String>::new());
    let helper = include_str!("../../../crates/writfold-runtime/src/own_home.rs");
    let copies: Vec<&PathBuf> = found
        .iter()
        .filter(|path| path.ends_with("own_home/mod.rs"))
        .collect();
    assert_eq!(copies.len(), 2, "{copies:?}");
    for copy in copies {
        assert_eq!(std::fs::read_to_string(copy)?, helper, "{}", copy.display());
    }
    // The scan reached both kinds.
    assert!(
        found
            .iter()
            .any(|path| path.ends_with("tests/streaming.py"))
    );
    assert!(found.iter().any(|path| path.ends_with("tests/scripted.rs")));
    Ok(())
}

#[test]
fn the_rule_finds_each_way_past_the_helpers() {
    let rust = concat!("Command::", "new(\"x\")");
    assert!(past(Path::new("a/writfold/tests/t.rs"), rust).is_some());
    assert!(
        past(
            Path::new("a/writfold/tests/t.rs"),
            "testdir::command(\"x\")"
        )
        .is_none()
    );
    let script = Path::new("apps/writfold-agent/tests/new.py");
    assert!(past(script, "import own_home\nA = own_home.binary(1)\n").is_none());
    assert!(past(script, "A = sys.argv[1]\n").is_some());
    assert!(past(script, "A = 'target/debug/writfold'\n").is_some());
}

#[test]
fn a_program_started_by_the_helper_has_none_of_the_operators_folders() {
    let command = writfold_runtime::testdir::command("true");
    for name in writfold_runtime::testdir::OWN {
        let set = (command.get_envs())
            .find(|(key, _)| *key == name)
            .and_then(|(_, value)| value);
        let folder = set.map(PathBuf::from).unwrap_or_default();
        assert!(folder.is_dir(), "{name}");
        assert_ne!(std::env::var_os(name), Some(folder.into_os_string()));
    }
}
