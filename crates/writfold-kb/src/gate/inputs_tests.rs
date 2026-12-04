use super::{Input, bind, canonical, moved, read, well_formed, whole};
use std::path::{Path, PathBuf};

fn dir(name: &str) -> PathBuf {
    let base = std::env::temp_dir().join(format!("writfold-inputs-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    base
}

fn put(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, text)
}

fn entries(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

fn bound(gates: &Path, list: &[&str]) -> Result<Vec<Input>, (usize, String)> {
    let e = entries(list);
    bind(&e, read(gates, &e))
}

fn ok(gates: &Path, list: &[&str]) -> std::io::Result<Vec<Input>> {
    bound(gates, list).map_err(|e| std::io::Error::other(e.1))
}

#[test]
fn entries_are_relative_paths_inside_the_directory() {
    for good in ["vale.ini", "styles/", "a/b.yml", "a/b/"] {
        assert!(well_formed(good), "{good}");
    }
    for bad in ["", "/", "../x", "/abs", "a//b", "a\\b", "x/../y/"] {
        assert!(!well_formed(bad), "{bad}");
    }
}

#[test]
fn a_tree_binds_its_members_and_their_bytes() -> std::io::Result<()> {
    let gates = dir("tree");
    let all = ["empty/", "styles/", "vale.ini"];
    put(&gates.join("vale.ini"), "StylesPath = styles\n")?;
    put(&gates.join("styles/Team/a.yml"), "a\n")?;
    put(&gates.join("styles/b.yml"), "b\n")?;
    std::fs::create_dir_all(gates.join("empty"))?;
    let inputs = ok(&gates, &all)?;
    let members: Vec<&str> = (inputs.iter())
        .flat_map(|i| i.members.iter().map(|(p, _)| p.as_str()))
        .collect();
    assert_eq!(members, ["styles/Team/a.yml", "styles/b.yml", "vale.ini"]);
    assert!(
        inputs[0].members.is_empty(),
        "an empty directory binds as empty"
    );
    let first = canonical(&inputs);
    assert!(
        first.starts_with("inputs=[\"empty/\",\"styles/\",\"vale.ini\"]\n"),
        "{first}"
    );
    assert_eq!(moved(&gates, &inputs), None);

    // Bytes only, then membership only: each changes the canonical lines.
    put(&gates.join("styles/b.yml"), "b2\n")?;
    assert_ne!(canonical(&ok(&gates, &all)?), first);
    assert!(moved(&gates, &inputs).is_some());
    put(&gates.join("styles/b.yml"), "b\n")?;
    put(&gates.join("empty/new.yml"), "")?;
    assert_ne!(canonical(&ok(&gates, &all)?), first);
    assert!(moved(&gates, &inputs).is_some());
    std::fs::remove_file(gates.join("empty/new.yml"))?;
    assert_eq!(moved(&gates, &inputs), None, "back to the bound bytes");
    assert_eq!(canonical(&ok(&gates, &all)?), first);
    assert_eq!(canonical(&[]), "", "no inputs, no line");
    let _ = std::fs::remove_dir_all(&gates);
    Ok(())
}

#[test]
fn what_does_not_read_is_never_an_empty_inventory() -> std::io::Result<()> {
    let gates = dir("unread");
    put(&gates.join("vale.ini"), "x\n")?;
    put(&gates.join("styles/a.yml"), "a\n")?;
    put(&gates.join("outside.yml"), "o\n")?;
    let missing = bound(&gates, &["nope.ini"]);
    assert!(missing.is_err_and(|(at, why)| at == 0 && why.contains("nope.ini")));
    let gone = bound(&gates, &["gone/", "vale.ini"]);
    assert!(gone.is_err_and(|(at, why)| at == 0 && why.contains("not a directory")));
    assert!(bound(&gates, &["styles"]).is_err(), "a directory without /");
    assert!(bound(&gates, &["vale.ini/"]).is_err(), "a file with /");
    let link = gates.join("styles/link.yml");
    if std::os::unix::fs::symlink(gates.join("outside.yml"), &link).is_ok() {
        let e = entries(&["styles/"]);
        let reads = read(&gates, &e);
        assert!(
            reads[0].listed && !whole(&reads),
            "a link is an unread member"
        );
        let linked = bind(&e, reads);
        assert!(linked.is_err_and(|(_, why)| why.contains("symbolic link")));
    }
    let _ = std::fs::remove_dir_all(&gates);
    Ok(())
}

#[test]
fn inputs_that_stop_reading_did_not_hold() -> std::io::Result<()> {
    let gates = dir("stop");
    put(&gates.join("styles/a.yml"), "a\n")?;
    let inputs = ok(&gates, &["styles/"])?;
    std::fs::remove_dir_all(gates.join("styles"))?;
    let note = moved(&gates, &inputs);
    assert!(note.is_some_and(|n| n.contains("outcome is unknown")));
    let _ = std::fs::remove_dir_all(&gates);
    Ok(())
}
