//! Unit tests for `owners.toml` and `xtask owners` (#1695).
use super::{FILE, check, parse};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        let id = N.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "writfold-xtask-owners-{}-{tag}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        let _ = fs::create_dir_all(&path);
        TempDir(path)
    }

    fn write(&self, rel: &str, content: &str) {
        let full = self.0.join(rel);
        if let Some(parent) = full.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(full, content);
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn path_mark_catches_breach_allows_second_and_checks_held_by() -> Result<(), String> {
    let dir = TempDir::new("path");
    dir.write(
        "crates/writfold-index/src/files.rs",
        "pub fn read() { let _ = std::fs::read(\"a\"); }\n",
    );
    dir.write(
        "crates/writfold-kb/src/other.rs",
        "pub fn bad() { let _ = std::fs::read(\"b\"); }\n",
    );
    dir.write("tests/diff.rs", "// holds second\n");
    dir.write(
        FILE,
        r#"
[[concept]]
name = "read-a-file"
what = "read a file"
owner = "crates/writfold-index/src/files.rs"
in = ["crates/writfold-kb", "crates/writfold-index"]
marks = [{ path = "fs::read" }]
"#,
    );
    let out = check(dir.path())?;
    assert_eq!(out.diagnostics.len(), 1);
    let d = &out.diagnostics[0];
    assert_eq!(d["rule"], "plain-read");
    assert_eq!(d["path"], "crates/writfold-kb/src/other.rs");
    assert_eq!(d["line"], 1);
    assert!(d["message"].as_str().unwrap_or("").contains("read-a-file"));
    assert!(
        d["message"]
            .as_str()
            .unwrap_or("")
            .contains("crates/writfold-index/src/files.rs")
    );

    dir.write(
        FILE,
        r#"
[[concept]]
name = "read-a-file"
what = "read a file"
owner = "crates/writfold-index/src/files.rs"
in = ["crates/writfold-kb", "crates/writfold-index"]
marks = [{ path = "fs::read" }]
second = [{ module = "crates/writfold-kb/src/other.rs", held_by = "tests/diff.rs", why = "tested equal" }]
"#,
    );
    let ok = check(dir.path())?;
    assert!(ok.diagnostics.is_empty(), "{:?}", ok.diagnostics);

    dir.write(
        FILE,
        r#"
[[concept]]
name = "read-a-file"
what = "read a file"
owner = "crates/writfold-index/src/files.rs"
marks = [{ path = "fs::read" }]
second = [{ module = "crates/writfold-kb/src/other.rs", held_by = "tests/missing.rs", why = "gone" }]
"#,
    );
    let missing = check(dir.path())?;
    assert_eq!(missing.diagnostics.len(), 1);
    assert_eq!(missing.diagnostics[0]["rule"], "owners-second");
    Ok(())
}

#[test]
fn literal_and_item_marks_catch_breaches_and_allow_second() -> Result<(), String> {
    let dir = TempDir::new("lit-item");
    dir.write(
        "crates/a/src/owner.rs",
        "pub const K: &str = \"secret_field\";\npub enum Move { Up, Down }\n",
    );
    dir.write(
        "crates/a/src/breach.rs",
        "pub fn f() -> &'static str { \"has secret_field\" }\npub enum Dir { Up, Down }\n",
    );
    dir.write(
        FILE,
        r#"
[[concept]]
name = "lit-concept"
what = "literal owner"
owner = "crates/a/src/owner.rs"
marks = [{ literal = "secret_field" }]

[[concept]]
name = "item-concept"
what = "item owner"
owner = "crates/a/src/owner.rs"
marks = [{ item = "enum with variants Up and Down" }]
"#,
    );
    let out = check(dir.path())?;
    assert_eq!(out.diagnostics.len(), 2, "{:?}", out.diagnostics);
    assert_eq!(out.diagnostics[0]["path"], "crates/a/src/breach.rs");
    assert_eq!(out.diagnostics[0]["line"], 1);
    assert_eq!(out.diagnostics[1]["path"], "crates/a/src/breach.rs");
    assert_eq!(out.diagnostics[1]["line"], 2);

    dir.write(
        FILE,
        r#"
[[concept]]
name = "lit-concept"
what = "literal owner"
owner = "crates/a/src/owner.rs"
marks = [{ literal = "secret_field" }]
second = [{ module = "crates/a/src/breach.rs", apart = "distinct record" }]

[[concept]]
name = "item-concept"
what = "item owner"
owner = "crates/a/src/owner.rs"
marks = [{ item = "enum with variants Up and Down" }]
second = [{ module = "crates/a/src/breach.rs", apart = "distinct enum" }]
"#,
    );
    let ok = check(dir.path())?;
    assert!(ok.diagnostics.is_empty(), "{:?}", ok.diagnostics);
    Ok(())
}

#[test]
fn callers_refuses_unlisted_caller_unknown_part_and_overlapping_part() -> Result<(), String> {
    let dir = TempDir::new("callers");
    dir.write("crates/view/src/words.rs", "pub fn rank() {}\n");
    dir.write("crates/view/src/slash.rs", "use crate::words::rank;\n");
    dir.write("crates/view/src/paths.rs", "use crate::words;\n");
    dir.write(
        FILE,
        r#"
[[concept]]
name = "words-that-act"
what = "trigger matching"
owner = "crates/view/src/words.rs"
parts = ["which rows match", "their order"]
callers = [
  { module = "slash", own = ["which rows match"] },
]
"#,
    );
    let unlisted = check(dir.path())?;
    assert_eq!(unlisted.diagnostics.len(), 1);
    assert_eq!(unlisted.diagnostics[0]["rule"], "owners-caller");

    dir.write(
        FILE,
        r#"
[[concept]]
name = "words-that-act"
what = "trigger matching"
owner = "crates/view/src/words.rs"
parts = ["which rows match", "their order"]
callers = [
  { module = "slash", own = ["which rows match"] },
  { module = "paths", own = ["which rows match", "not a listed part"] },
]
"#,
    );
    let bad = check(dir.path())?;
    let rules: Vec<&str> = bad
        .diagnostics
        .iter()
        .filter_map(|d| d["rule"].as_str())
        .collect();
    assert!(rules.contains(&"owners-caller-overlap"), "{rules:?}");
    assert!(rules.contains(&"owners-caller-part"), "{rules:?}");

    dir.write(
        FILE,
        r#"
[[concept]]
name = "words-that-act"
what = "trigger matching"
owner = "crates/view/src/words.rs"
parts = ["which rows match", "their order"]
callers = [
  { module = "slash", own = ["which rows match"] },
  { module = "paths", own = ["their order"] },
]
"#,
    );
    let ok = check(dir.path())?;
    assert!(ok.diagnostics.is_empty(), "{:?}", ok.diagnostics);
    Ok(())
}

#[test]
fn lower_shrinks_and_removes_but_never_raises_a_count() {
    let input = r#"[[concept]]
name = "demo"
what = "demo"
owner = "crates/a/src/o.rs"
against = [
  { module = "crates/a/src/one.rs", sites = 3 },
  { module = "crates/a/src/two.rs", sites = 2 },
  { module = "crates/a/src/three.rs", sites = 1 },
]
"#;
    let mut counts = BTreeMap::new();
    counts.insert(("demo".into(), "crates/a/src/one.rs".into()), 1);
    counts.insert(("demo".into(), "crates/a/src/two.rs".into()), 5);
    let (out, changed) = parse::lowered(input, &counts);
    assert_eq!(changed, 2);
    assert!(out.contains("one.rs\", sites = 1"), "{out}");
    assert!(out.contains("two.rs\", sites = 2"), "{out}");
    assert!(!out.contains("three.rs"), "{out}");
}
