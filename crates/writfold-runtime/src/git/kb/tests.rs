use super::parse_status;

#[test]
fn status_entries_and_branch() -> Result<(), super::GitError> {
    let raw = b"# branch.oid 0123456789012345678901234567890123456789\0# branch.head main\0\
1 .M N... 100644 100644 100644 aa bb notes/a b.md\0? new.md\0\
2 R. N... 100644 100644 100644 aa bb R100 to.md\0from.md\0";
    let status = parse_status(raw)?;
    assert_eq!(status.branch.as_deref(), Some("main"));
    assert!(status.head.is_some());
    let paths: Vec<_> = status.dirty.iter().map(|d| d.path.as_str()).collect();
    assert_eq!(paths, ["notes/a b.md", "new.md", "to.md"]);
    assert_eq!(status.dirty[2].origin.as_deref(), Some("from.md"));
    Ok(())
}

#[test]
fn status_upstream_and_ahead_behind() -> Result<(), super::GitError> {
    let raw = b"# branch.oid 0123456789012345678901234567890123456789\0# branch.head main\0\
# branch.upstream origin/main\0# branch.ab +3 -1\0";
    let status = parse_status(raw)?;
    assert_eq!(status.upstream.as_deref(), Some("origin/main"));
    assert_eq!(status.ab, Some((3, 1)));
    let gone = parse_status(b"# branch.head main\0# branch.upstream origin/gone\0")?;
    assert_eq!(
        (gone.upstream.as_deref(), gone.ab),
        (Some("origin/gone"), None)
    );
    Ok(())
}

#[test]
fn the_work_trees_mode_is_the_last_of_an_entrys_modes() -> Result<(), super::GitError> {
    // HEAD, index, work tree; for a path that is not merged, three stages
    // and then the work tree. An untracked path has none.
    let raw = b"1 .M N... 100644 100755 120000 aa bb a\0\
2 R. N... 100644 100644 100755 aa bb R100 to\0from\0\
u UU N... 100644 100644 100644 160000 aa bb cc sub dir\0\
1 .D N... 100644 100644 000000 aa bb gone\0? new\0";
    let status = parse_status(raw)?;
    let seen: Vec<_> = (status.dirty.iter())
        .map(|d| (d.path.as_str(), d.mode))
        .collect();
    // What HEAD holds: `mH` and `hH`; none where HEAD has no such path,
    // and none for a path that is not merged, which the status marks.
    let heads: Vec<_> = (status.dirty.iter())
        .map(|d| d.head.as_ref().map(|(mode, id)| (*mode, id.as_str())))
        .collect();
    assert_eq!(
        heads,
        [
            Some((0o100_644, "aa")),
            Some((0o100_644, "aa")),
            None,
            Some((0o100_644, "aa")),
            None
        ]
    );
    assert!(status.unmerged);
    let added = parse_status(b"1 A. N... 000000 100644 100644 00 bb new\0? other\0")?;
    assert_eq!(added.dirty[0].head, None);
    assert!(!added.unmerged);
    assert_eq!(
        seen,
        [
            ("a", Some(0o120_000)),
            ("to", Some(0o100_755)),
            ("sub dir", Some(0o160_000)),
            ("gone", Some(0)),
            ("new", None),
        ]
    );
    Ok(())
}
