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

/// A KB that is a linked work tree keeps its repository's Git directories
/// read-only where a command writes the folder they lie in (#1440). The
/// arguments are looked at, so this runs where there is no sandbox too.
#[test]
fn a_linked_kbs_repository_stays_read_only_where_it_lies() -> Result<(), Box<dyn std::error::Error>>
{
    let held = crate::testdir::Dir::new("sandbox-linked-kb")?;
    let top = std::fs::canonicalize(&held)?;
    let (tree, main, kb) = (top.join("tree"), top.join("approved/main"), top.join("kb"));
    for folder in [&tree, &main, &kb] {
        std::fs::create_dir_all(folder)?;
    }
    let common = main.join(".git");
    let own = common.join("worktrees/kb");
    for folder in [&own, &common.join("objects"), &common.join("refs")] {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::write(common.join("HEAD"), "ref: refs/heads/main\n")?;
    std::fs::write(own.join("HEAD"), "ref: refs/heads/kb\n")?;
    std::fs::write(own.join("commondir"), "../..\n")?;
    std::fs::write(
        own.join("gitdir"),
        format!("{}\n", kb.join(".git").display()),
    )?;
    std::fs::write(kb.join(".git"), format!("gitdir: {}\n", own.display()))?;
    let more = Folders {
        work: Vec::new(),
        keep: Vec::new(),
        read: Vec::new(),
        write: vec![top.join("approved")],
    };
    let tools = Tools::default();
    let argv = ["true".to_owned()];
    let mut spec = spec_of(&tree, &more, &tools, &argv);
    spec.kb = &kb;
    let made = command(&spec);
    let args: Vec<_> = made.get_args().collect();
    let at = |flag: &str, path: &Path| args.windows(3).position(|a| a[0] == flag && a[2] == path);
    let written =
        at("--bind", &top.join("approved")).or_else(|| at("--bind-fd", &top.join("approved")));
    let kept = at("--ro-bind", &common);
    assert!(written.is_some() && kept > written, "{args:?}");
    Ok(())
}

/// A work tree that lies in its repository's Git directory, as a child's own
/// tree does, is writable to a command that may write; the Git directory
/// around it, another tree beside it and its own `.git` file are not.
#[test]
fn a_tree_inside_its_git_directory_is_written_and_nothing_around_it()
-> Result<(), Box<dyn std::error::Error>> {
    if !available() {
        return Ok(());
    }
    let held = crate::testdir::Dir::new("sandbox-own-tree")?;
    let top = std::fs::canonicalize(&held)?;
    let common = top.join("project/.git");
    let trees = common.join("writfold/trees");
    let (tree, other) = (trees.join("s-1"), trees.join("s-2"));
    for folder in [
        &tree,
        &other,
        &common.join("objects"),
        &common.join("refs"),
        &common.join("worktrees/s-1"),
    ] {
        std::fs::create_dir_all(folder)?;
    }
    let own = common.join("worktrees/s-1");
    std::fs::write(common.join("HEAD"), "ref: refs/heads/main\n")?;
    std::fs::write(common.join("config"), "")?;
    std::fs::write(own.join("HEAD"), "ref: refs/heads/main\n")?;
    std::fs::write(own.join("commondir"), "../..\n")?;
    std::fs::write(
        own.join("gitdir"),
        format!("{}\n", tree.join(".git").display()),
    )?;
    std::fs::write(tree.join(".git"), format!("gitdir: {}\n", own.display()))?;
    let script = format!(
        "for at in new .git {common}/config {common}/new {other}/new {own}/HEAD; \
         do (echo x >> $at) 2>/dev/null && echo wrote $at || echo kept $at; done",
        common = common.display(),
        other = other.display(),
        own = own.display(),
    );
    let argv = ["/bin/sh".to_owned(), "-c".to_owned(), script];
    let (more, tools) = (Folders::default(), Tools::default());
    let ran = command(&Spec {
        write: true,
        ..spec_of(&tree, &more, &tools, &argv)
    })
    .output()?;
    let said = String::from_utf8_lossy(&ran.stdout);
    let wrote: Vec<&str> = said.lines().filter(|l| l.starts_with("wrote")).collect();
    assert_eq!(wrote, ["wrote new"], "{said} {ran:?}");
    assert_eq!(said.lines().count(), 6, "{said}");
    Ok(())
}

/// A child's own tree inside `<common-git-dir>/writfold/child-trees/<id>` stays
/// writable when a sibling linked worktree of the same repo is in `more.work`,
/// while `<common-git-dir>`, `tree/.git`, and `tree/.writfold` stay read-only
/// (#1914).
#[test]
fn an_own_tree_stays_writable_with_a_sibling_worktree_in_more_work()
-> Result<(), Box<dyn std::error::Error>> {
    let held = crate::testdir::Dir::new("sandbox-own-tree-sibling")?;
    let top = std::fs::canonicalize(&held)?;
    let common = top.join("project/.git");
    let tree = common.join("writfold/child-trees/s-1");
    let sibling = top.join("sibling");
    let own = common.join("worktrees/s-1");
    let sib_git = common.join("worktrees/sibling");
    for folder in [
        &tree,
        &tree.join(".writfold"),
        &sibling,
        &common.join("objects"),
        &common.join("refs"),
        &own,
        &sib_git,
    ] {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::write(common.join("HEAD"), "ref: refs/heads/main\n")?;
    std::fs::write(common.join("config"), "")?;
    for (wt, gd) in [(&tree, &own), (&sibling, &sib_git)] {
        std::fs::write(gd.join("HEAD"), "ref: refs/heads/main\n")?;
        std::fs::write(gd.join("commondir"), "../..\n")?;
        std::fs::write(
            gd.join("gitdir"),
            format!("{}\n", wt.join(".git").display()),
        )?;
        std::fs::write(wt.join(".git"), format!("gitdir: {}\n", gd.display()))?;
    }
    let more = Folders {
        work: vec![sibling.clone()],
        ..Folders::default()
    };
    let tools = Tools::default();
    let script = format!(
        "for at in new .git .writfold/keep {common}/config {common}/new; \
         do (echo x >> $at) 2>/dev/null && echo wrote $at || echo kept $at; done",
        common = common.display(),
    );
    let argv = ["/bin/sh".to_owned(), "-c".to_owned(), script];
    let spec = Spec {
        write: true,
        ..spec_of(&tree, &more, &tools, &argv)
    };
    let made = command(&spec);
    let args: Vec<_> = made.get_args().collect();
    let last_of = |flag: &str, path: &Path| {
        args.windows(3)
            .enumerate()
            .filter(|(_, a)| a[0] == flag && a[2] == path)
            .map(|(i, _)| i)
            .next_back()
    };
    let common_ro = last_of("--ro-bind", &common).or_else(|| last_of("--ro-bind-fd", &common));
    let tree_rw = last_of("--bind", &tree);
    let dot_git_ro = last_of("--ro-bind", &tree.join(".git"));
    let dot_wf_ro = last_of("--ro-bind", &tree.join(".writfold"));
    assert!(
        tree_rw > common_ro && dot_git_ro > tree_rw && dot_wf_ro > tree_rw,
        "expected tree rw ({tree_rw:?}) after common ro ({common_ro:?}) and .git/.writfold ro ({dot_git_ro:?}, {dot_wf_ro:?}) after tree rw: {args:?}"
    );
    if available() {
        let ran = command(&spec).output()?;
        let said = String::from_utf8_lossy(&ran.stdout);
        let wrote: Vec<&str> = said.lines().filter(|l| l.starts_with("wrote")).collect();
        assert_eq!(wrote, ["wrote new"], "{said} {ran:?}");
        assert_eq!(said.lines().count(), 5, "{said}");
    }
    Ok(())
}

/// A declared output that holds the KB, or a Git directory, does not make
/// it writable (#1518): what is kept read-only is bound after the outputs,
/// and the folders between are held where they are.
#[test]
fn an_output_that_holds_a_kept_place_leaves_it_read_only() -> Result<(), Box<dyn std::error::Error>>
{
    if !available() {
        return Ok(());
    }
    let held = crate::testdir::Dir::new("sandbox-outputs")?;
    let tree = std::fs::canonicalize(&held)?;
    let (out, kb) = (tree.join("out"), tree.join("out/docs/kb"));
    std::fs::create_dir_all(&kb)?;
    std::fs::write(kb.join("note"), "kept")?;
    let script = "echo x > out/made && \
        ! echo x > out/docs/kb/note && ! echo x > out/docs/kb/new && \
        ! mv out/docs out/moved";
    let argv = ["sh", "-c", script].map(str::to_owned);
    let (more, tools) = (Folders::default(), Tools::default());
    let outputs = [out.clone()];
    let mut spec = spec_of(&tree, &more, &tools, &argv);
    (spec.kb, spec.outputs) = (&kb, &outputs);
    let done = command(&spec).output()?;
    let said = String::from_utf8_lossy(&done.stderr);
    assert!(done.status.success(), "{said}");
    assert_eq!(std::fs::read_to_string(kb.join("note"))?, "kept");
    assert!(
        out.join("made").exists() && !kb.join("new").exists() && !tree.join("out/moved").exists()
    );
    Ok(())
}

/// An output is bound as it was judged: one that leads elsewhere by the
/// time the command starts is not mounted, and nothing runs (#1518).
#[test]
fn an_output_swapped_for_a_link_is_not_bound() -> Result<(), Box<dyn std::error::Error>> {
    if !available() || !by_descriptor() {
        return Ok(());
    }
    let held = crate::testdir::Dir::new("sandbox-output-swapped")?;
    let tree = std::fs::canonicalize(&held)?;
    let (out, other) = (tree.join("out"), tree.join("other"));
    std::fs::create_dir_all(&out)?;
    std::fs::create_dir_all(&other)?;
    let argv = ["sh", "-c", "echo x > out/made"].map(str::to_owned);
    let (more, tools) = (Folders::default(), Tools::default());
    let outputs = [out.clone()];
    let mut spec = spec_of(&tree, &more, &tools, &argv);
    spec.outputs = &outputs;
    let mut command = command(&spec);
    std::fs::remove_dir(&out)?;
    std::os::unix::fs::symlink(&other, &out)?;
    let done = command.output()?;
    let said = String::from_utf8_lossy(&done.stderr);
    assert_eq!(done.status.code(), Some(126), "{said}");
    assert!(said.contains("does not lead where it did"), "{said}");
    assert!(!other.join("made").exists());
    Ok(())
}
