//! Only the engine's dispatch makes a [`Permit`] (#464). The compiler keeps
//! its field private to `engine/agents.rs`; this keeps that file honest:
//! exactly one construction, inside `fn dispatch`, after the turn kernel's
//! `Dispatch` answer.
use std::{fs, path::Path};

fn sources(dir: &Path, out: &mut Vec<(String, String)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs")
            && let Ok(text) = fs::read_to_string(&path)
        {
            out.push((path.display().to_string(), text));
        }
    }
}

#[test]
fn only_the_engines_dispatch_makes_a_permit() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources(&root, &mut files);
    assert!(!files.is_empty(), "no sources under {}", root.display());
    let mut sites = Vec::new();
    for (path, text) in &files {
        for (index, _) in text.match_indices("Permit {") {
            let before = &text[..index];
            if before.ends_with("struct ") || before.ends_with("impl ") {
                continue;
            }
            let function = before
                .rfind("fn ")
                .map(|at| &before[at + 3..])
                .and_then(|rest| rest.split('(').next())
                .unwrap_or_default();
            sites.push((path.clone(), function.to_owned()));
        }
    }
    assert_eq!(sites.len(), 1, "one construction of Permit: {sites:?}");
    for (path, function) in &sites {
        assert!(path.ends_with("engine/agents.rs"), "{path}");
        assert_eq!(function, "dispatch");
    }
}
