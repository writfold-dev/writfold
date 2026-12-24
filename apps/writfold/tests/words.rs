//! No text tells a person to type the agent's file name (#1153): the command
//! is `writfold`. The name on disk and in data does not change.
use std::path::Path;

/// `writfold-agent` used as a command: followed by a sign-in verb or an option.
fn told_to_type(row: &str) -> bool {
    row.split("writfold-agent").skip(1).any(|after| {
        let after = after.trim_start_matches(['`', '\'', '"']);
        let Some(next) = after.strip_prefix(' ') else {
            return false;
        };
        let verb = ["login", "logout", "status"]
            .iter()
            .any(|verb| next.starts_with(verb));
        verb || next.starts_with("--")
    })
}

/// Rows of `text` that tell it, outside install.md's "By hand" part and
/// cargo's own `-p writfold-agent`.
fn told(name: &str, text: &str) -> Vec<String> {
    let mut by_hand = false;
    let mut found = Vec::new();
    for (at, row) in text.lines().enumerate() {
        if name == "install.md" && row.starts_with("## ") {
            by_hand = row == "## By hand";
        }
        if !by_hand && !row.contains("-p writfold-agent") && told_to_type(row) {
            found.push(format!("{name}:{}: {row}", at + 1));
        }
    }
    found
}

fn search(dir: &Path, found: &mut Vec<String>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            search(&path, found)?;
            continue;
        }
        let name = path.file_name().and_then(|name| name.to_str());
        let Some(name) = name.filter(|name| *name != "changes.md") else {
            continue;
        };
        if name.ends_with(".rs") || name.ends_with(".md") {
            found.extend(told(name, &std::fs::read_to_string(&path)?));
        }
    }
    Ok(())
}

#[test]
fn no_source_and_no_guide_says_to_type_the_agents_name() -> std::io::Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut found = Vec::new();
    for app in std::fs::read_dir(root.join("apps"))? {
        let source = app?.path().join("src");
        if source.is_dir() {
            search(&source, &mut found)?;
        }
    }
    search(&root.join("docs/guide"), &mut found)?;
    assert_eq!(found, Vec::<String>::new());
    Ok(())
}

#[test]
fn the_search_sees_what_it_looks_for() {
    for row in [
        "run `writfold-agent login`",
        "`writfold-agent --kb DIR`",
        "writfold-agent status",
    ] {
        assert!(told_to_type(row), "{row}");
    }
    for row in [
        "the file `writfold-agent`, beside",
        "writfold-agent-profile/2",
    ] {
        assert!(!told_to_type(row), "{row}");
    }
}
