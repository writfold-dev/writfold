use super::{Folders, Spec, Tools, available, by_descriptor, command};
use std::path::{Path, PathBuf};

/// A folder that is a tool root and a call's folder to read is bound
/// once, so the cover over its credential files stays (#956, #981).
#[test]
fn a_tool_root_is_not_bound_again_to_be_read() {
    let (tree, folder) = (Path::new("/w/tree"), PathBuf::from("/h/tool"));
    let more = Folders {
        work: Vec::new(),
        keep: Vec::new(),
        read: vec![folder.clone(), "/h/other".into()],
        write: Vec::new(),
    };
    let tools = Tools {
        bind: vec![folder.clone()],
        ..Tools::default()
    };
    let made = command(&Spec {
        tree,
        kb: tree,
        write: false,
        network: false,
        more: &more,
        outputs: &[],
        tools: &tools,
        cwd: tree,
        env: &[],
        argv: &["true".to_owned()],
    });
    let args: Vec<_> = made.get_args().collect();
    let binds = |of: &str| {
        // By path the source is the folder, by descriptor a number.
        let three = |a: &&[&std::ffi::OsStr]| {
            a[2] == of && ((a[0] == "--ro-bind" && a[1] == of) || a[0] == "--ro-bind-fd")
        };
        args.windows(3).filter(three).count()
    };
    assert_eq!(binds("/h/tool"), 1);
    assert_eq!(binds("/h/other"), 1);
}

fn spec_of<'a>(
    tree: &'a Path,
    more: &'a Folders,
    tools: &'a Tools,
    argv: &'a [String],
) -> Spec<'a> {
    Spec {
        tree,
        kb: tree,
        write: false,
        network: false,
        more,
        outputs: &[],
        tools,
        cwd: tree,
        env: &[],
        argv,
    }
}

/// #1002: a folder swapped for a link after it was judged, and after the
/// command was built, is not bound in its place.
#[test]
fn a_folder_swapped_for_a_link_is_not_bound() -> Result<(), Box<dyn std::error::Error>> {
    if !available() || !by_descriptor() {
        return Ok(());
    }
    let root = std::env::temp_dir().join(format!("writfold-bind-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for folder in ["tree", "judged", "tool", "other"] {
        std::fs::create_dir_all(root.join(folder))?;
        std::fs::write(root.join(folder).join("name"), folder)?;
    }
    let root = std::fs::canonicalize(&root)?;
    let [tree, judged, tool, other] = ["tree", "judged", "tool", "other"].map(|one| root.join(one));
    let tools = Tools {
        bind: vec![tool.clone()],
        ..Tools::default()
    };
    let script = format!(
        "cat {0}/name {1}/name; ls /proc/$$/fd; touch {0}/new 2>/dev/null || echo read-only",
        judged.display(),
        tool.display()
    );
    let argv = ["/bin/sh".to_owned(), "-c".to_owned(), script];
    let read = Folders {
        read: vec![judged.clone()],
        ..Folders::default()
    };
    let ran = command(&spec_of(&tree, &read, &tools, &argv)).output()?;
    let said = String::from_utf8_lossy(&ran.stdout).into_owned();
    assert!(said.starts_with("judgedtool"), "{said} {ran:?}");
    assert!(said.ends_with("read-only\n"), "{said}");
    // No descriptor of a host folder is left in the sandbox.
    assert!(
        !said.lines().any(|line| line == "10" || line == "11"),
        "{said}"
    );

    let write = Folders {
        write: vec![judged.clone()],
        ..Folders::default()
    };
    let mut built = command(&spec_of(&tree, &write, &tools, &argv));
    std::fs::rename(&judged, root.join("away"))?;
    std::os::unix::fs::symlink(&other, &judged)?;
    let ran = built.output()?;
    assert_eq!(ran.status.code(), Some(126), "{ran:?}");
    assert!(ran.stdout.is_empty(), "{ran:?}");
    assert!(!other.join("new").exists());
    std::fs::remove_dir_all(&root)?;
    Ok(())
}

/// #1002: the same holds for a work folder and for a repository kept
/// read-only inside it (#1293).
#[test]
fn a_work_folder_swapped_for_a_link_is_not_bound() -> Result<(), Box<dyn std::error::Error>> {
    if !available() || !by_descriptor() {
        return Ok(());
    }
    let root = std::env::temp_dir().join(format!("writfold-work-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for folder in ["tree", "work/inner/.git", "other/inner/.git"] {
        std::fs::create_dir_all(root.join(folder))?;
    }
    let root = std::fs::canonicalize(&root)?;
    let [tree, work, other] = ["tree", "work", "other"].map(|one| root.join(one));
    let script = format!(
        "touch {0}/new && echo wrote; touch {0}/inner/.git/new 2>/dev/null || echo read-only",
        work.display()
    );
    let argv = ["/bin/sh".to_owned(), "-c".to_owned(), script];
    let more = Folders {
        work: vec![work.clone()],
        keep: vec![work.join("inner/.git")],
        ..Folders::default()
    };
    let tools = Tools::default();
    let spec = Spec {
        write: true,
        ..spec_of(&tree, &more, &tools, &argv)
    };
    let ran = command(&spec).output()?;
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "wrote\nread-only\n",
        "{ran:?}"
    );
    for swapped in [work.join("inner/.git"), work.clone()] {
        let mut built = command(&spec);
        std::fs::remove_file(work.join("new")).or_else(|why| match why.kind() {
            std::io::ErrorKind::NotFound => Ok(()),
            _ => Err(why),
        })?;
        std::fs::rename(&swapped, root.join("away"))?;
        std::os::unix::fs::symlink(&other, &swapped)?;
        let ran = built.output()?;
        assert_eq!(ran.status.code(), Some(126), "{ran:?}");
        assert!(ran.stdout.is_empty(), "{ran:?}");
        assert!(!other.join("new").exists());
        std::fs::remove_file(&swapped)?;
        std::fs::rename(root.join("away"), &swapped)?;
    }
    std::fs::remove_dir_all(&root)?;
    Ok(())
}
