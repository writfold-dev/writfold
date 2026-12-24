//! What the host finds about a folder, what the operator typed and what a
//! resume drops.
use super::*;
use writfold_runtime::testdir::Dir;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn canonical(dir: &Dir, name: &str) -> Result<PathBuf, std::io::Error> {
    let path = dir.join(name);
    std::fs::create_dir_all(&path)?;
    std::fs::canonicalize(path)
}

fn session<'a>(tree: &'a Path, home: Option<&'a Path>, roots: &'a Roots) -> Session<'a> {
    Session {
        tree,
        kb: tree,
        home,
        roots,
    }
}

#[test]
fn a_typed_folder_is_found_from_the_tree_and_home_and_judged_where_it_leads() -> TestResult {
    let dir = Dir::new("work-typed")?;
    let home = canonical(&dir, "home")?;
    let tree = canonical(&dir, "home/repo")?;
    let beside = canonical(&dir, "home/beside")?;
    let keys = canonical(&dir, "home/.ssh")?;
    std::os::unix::fs::symlink(&keys, dir.join("home/innocent"))?;
    let roots = Roots::default();
    let at = session(&tree, Some(&home), &roots);
    let found = |words: &str| match typed(words, at) {
        Ok(WorkAsk::Add { path, place, by }) => Ok((path, place, by)),
        other => Err(format!("{words}: {other:?}")),
    };
    for words in ["../beside", "~/beside"] {
        let (path, place, by) = found(words)?;
        assert_eq!(Path::new(&path), beside, "{words}");
        assert!(
            writfold_core::native::approval::workable(place),
            "{words}: {place:?}"
        );
        assert_eq!(by, WorkBy::Typed);
    }
    assert!(found("~")?.1.holds_home);
    assert!(found("..")?.1.holds_home);
    assert!(found(".")?.1.holds_tree);
    let link = found("~/innocent")?;
    assert_eq!(Path::new(&link.0), keys, "the link is followed");
    assert!(link.1.sign_in, "{:?}", link.1);
    assert!(typed("~/none", at).is_err());
    assert_eq!(typed("  ", at), Ok(WorkAsk::List));
    assert_eq!(typed("drop 2", at), Ok(WorkAsk::Drop { id: 2 }));
    assert!(typed("drop two", at).is_err());
    Ok(())
}

#[test]
fn a_resume_drops_a_folder_that_leads_elsewhere_or_is_gone() -> TestResult {
    let dir = Dir::new("work-gone")?;
    let tree = canonical(&dir, "repo")?;
    let kept = canonical(&dir, "kept")?;
    let moved = canonical(&dir, "moved")?;
    let removed = canonical(&dir, "removed")?;
    std::fs::remove_dir(&moved)?;
    std::os::unix::fs::symlink(&kept, &moved)?;
    std::fs::remove_dir(&removed)?;
    let folders: Vec<String> = ([&kept, &moved, &removed].iter())
        .map(|path| path.display().to_string())
        .collect();
    let roots = Roots::default();
    let asks = gone(&folders, session(&tree, None, &roots));
    let dropped = |path: &Path| WorkAsk::Gone {
        path: path.display().to_string(),
    };
    assert_eq!(asks, [dropped(&moved), dropped(&removed)]);
    Ok(())
}

#[test]
fn an_absolute_path_names_the_innermost_folder_that_holds_it() -> TestResult {
    let dir = Dir::new("work-named")?;
    let outer = canonical(&dir, "outer")?;
    let inner = canonical(&dir, "outer/inner")?;
    let other = canonical(&dir, "other")?;
    std::os::unix::fs::symlink(&other, outer.join("out"))?;
    let folders = Folders::default();
    folders.set(&[outer.display().to_string(), inner.display().to_string()]);
    let named = |path: PathBuf| folders.named(&path.display().to_string());
    assert_eq!(named(outer.join("a")), Some(outer.clone()));
    assert_eq!(named(inner.join("new/b")), Some(inner));
    assert_eq!(named(other.join("a")), None);
    assert_eq!(named(outer.join("out/a")), None, "a link that leaves it");
    assert_eq!(folders.named("a/relative"), None);
    let climbs = outer.join("none/../../other/x");
    assert_eq!(named(climbs), None, "`..` after a part that is not there");
    Ok(())
}

/// Git's state by any name, `.writfold/` and a KB apart from the tree are no
/// work folder, and lie in none.
#[test]
fn what_no_tool_writes_is_no_work_folder() -> TestResult {
    let dir = Dir::new("work-reserved")?;
    let tree = canonical(&dir, "repo")?;
    let kb = canonical(&dir, "kb")?;
    for part in [
        "b/.git/hooks",
        "b/.writfold",
        "bare/objects",
        "bare/refs",
        "bare/hooks",
    ] {
        canonical(&dir, part)?;
    }
    std::fs::write(dir.join("bare/HEAD"), "ref: refs/heads/main\n")?;
    canonical(&dir, "linked")?;
    std::fs::write(dir.join("linked/HEAD"), "ref: refs/heads/topic\n")?;
    std::fs::write(dir.join("linked/commondir"), "../..\n")?;
    let roots = Roots::default();
    let at = Session {
        kb: &kb,
        ..session(&tree, None, &roots)
    };
    let found = |name: &str| {
        place(
            &std::fs::canonicalize(dir.join(name)).unwrap_or_default(),
            at,
        )
    };
    for name in [
        "b/.git",
        "b/.git/hooks",
        "b/.writfold",
        "bare",
        "bare/hooks",
        "linked",
        "kb",
    ] {
        assert!(found(name).reserved, "{name}: {:?}", found(name));
    }
    assert!(!found("b").reserved, "{:?}", found("b"));
    Ok(())
}

/// A folder that holds a tool root would show what the root has covered.
#[test]
fn a_folder_that_holds_a_tool_root_is_no_work_folder() -> TestResult {
    let dir = Dir::new("work-root")?;
    let tree = canonical(&dir, "repo")?;
    let folder = canonical(&dir, "b")?;
    let bin = canonical(&dir, "b/tools/bin")?;
    std::fs::write(bin.join(".env"), "TOKEN=x\n")?;
    let roots = Roots {
        bind: vec![bin.clone()],
        masked: vec![bin.join(".env")],
        ..Roots::default()
    };
    let at = session(&tree, None, &roots);
    assert!(place(&folder, at).tool_root);
    assert!(place(&bin, at).tool_root);
    Ok(())
}
