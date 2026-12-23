use super::*;
use crate::tools::run::inventory;
use writfold_runtime::testdir::Dir;

fn put(path: &Path, text: &str) -> std::io::Result<()> {
    // A new file moved into place, as tools that rewrite do: a new inode.
    let beside = path.with_extension("new");
    std::fs::write(&beside, text)?;
    std::fs::rename(beside, path)
}

#[test]
fn a_rewrite_with_the_same_bytes_is_not_a_change() -> std::io::Result<()> {
    let root = Dir::new("same-bytes")?;
    let big = "x".repeat(usize::try_from(FILE).unwrap_or(usize::MAX) + 1);
    for (name, text) in [
        ("same", "a"),
        ("edited", "a"),
        ("grown", "a"),
        ("big", &big),
    ] {
        std::fs::write(root.join(name), text)?;
    }
    let digests = Digests::default();
    let before = inventory::take(root.path(), root.path());
    digests.before(root.path(), &before);
    put(&root.join("same"), "a")?;
    put(&root.join("edited"), "b")?;
    put(&root.join("grown"), "aa")?;
    put(&root.join("big"), &big)?;
    put(&root.join("born"), "a")?;
    let after = inventory::take(root.path(), root.path());
    let mut changed = inventory::changed(&before, &after);
    assert_eq!(changed.len(), 5);
    let same = digests.unchanged(root.path(), (&before, &after), &mut changed);
    assert_eq!(same, 1);
    let named: Vec<_> = changed.iter().filter_map(|path| path.to_str()).collect();
    assert_eq!(named, ["big", "born", "edited", "grown"]);
    Ok(())
}

#[test]
fn a_file_with_no_digest_of_what_it_was_is_listed() -> std::io::Result<()> {
    let root = Dir::new("same-bytes-none")?;
    std::fs::write(root.join("a"), "a")?;
    let digests = Digests::default();
    let before = inventory::take(root.path(), root.path());
    put(&root.join("a"), "a")?;
    let after = inventory::take(root.path(), root.path());
    let mut changed = inventory::changed(&before, &after);
    let same = digests.unchanged(root.path(), (&before, &after), &mut changed);
    assert_eq!((same, changed.len()), (0, 1));
    Ok(())
}
