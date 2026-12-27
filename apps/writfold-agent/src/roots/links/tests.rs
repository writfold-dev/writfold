//! Two versions of one program: a command gets the one the operator's shell
//! does, or says which it got (#1112).
use super::*;
use std::os::unix::fs::{PermissionsExt, symlink};
use writfold_runtime::contain::{Folders, Spec, Tools, available};
use writfold_runtime::git::host::sandboxed;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// `near/node` goes through the folder link `current` to version 24, and a
/// plain version 18 comes later on the operator's `PATH`.
struct Machine {
    _dir: writfold_runtime::testdir::Dir,
    home: PathBuf,
    tree: PathBuf,
    near: PathBuf,
    old: PathBuf,
    bound: Vec<PathBuf>,
}

fn script(file: &Path, says: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(file.parent().unwrap_or(file))?;
    std::fs::write(file, format!("#!/bin/sh\necho {says}\n"))?;
    std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755))
}

fn machine(name: &str) -> std::io::Result<Machine> {
    let dir = writfold_runtime::testdir::Dir::new(&format!("links-{name}"))?;
    // Under `/tmp`, which the sandbox hides, as it hides a home folder.
    let home = std::fs::canonicalize(&dir)?;
    let (tree, near, old) = (home.join("tree"), home.join("near"), home.join("old"));
    std::fs::create_dir_all(&tree)?;
    std::fs::create_dir_all(&near)?;
    script(&home.join("gen24/bin/node"), "24")?;
    script(&old.join("node"), "18")?;
    symlink(home.join("gen24"), home.join("current"))?;
    symlink(home.join("current/bin/node"), near.join("node"))?;
    let bound = vec![old.clone(), home.join("gen24/bin"), near.clone()];
    Ok(Machine {
        _dir: dir,
        home,
        tree,
        near,
        old,
        bound,
    })
}

/// What `line` prints in a sandbox with `links`, the path in the operator's
/// order.
fn ran(at: &Machine, links: Vec<(PathBuf, PathBuf)>, line: &str) -> std::io::Result<String> {
    let tools = Tools {
        bind: at.bound.clone(),
        path: ordered(&at.bound, &[at.near.clone(), at.old.clone()]),
        links,
        ..Tools::default()
    };
    let argv = ["/bin/sh".to_owned(), "-c".to_owned(), line.to_owned()];
    let out = sandboxed(&Spec {
        tree: &at.tree,
        kb: &at.tree,
        write: false,
        network: false,
        more: &Folders::default(),
        outputs: &[],
        tools: &tools,
        cwd: &at.tree,
        env: &[],
        argv: &argv,
    })
    .output()?;
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[test]
fn a_name_gets_the_version_the_operators_shell_gets_also_from_a_program() -> TestResult {
    if !available() {
        return Ok(());
    }
    let at = machine("same")?;
    // By name, by a program that starts it by name, and by its whole path.
    let near = at.near.join("node");
    let line = format!("node; env node; {}", near.display());
    let links = folder_links(&at.bound, &at.bound, &at.home);
    assert_eq!(links, [(at.home.join("current"), at.home.join("gen24"))]);
    assert_eq!(ran(&at, links, &line)?, "24\n24\n24\n");
    // Without the link the old one answers, and nothing says so.
    assert_eq!(ran(&at, Vec::new(), "node")?, "18\n");
    Ok(())
}

#[test]
fn an_update_that_is_not_shown_yet_is_said() -> TestResult {
    let at = machine("stale")?;
    script(&at.home.join("gen30/bin/node"), "30")?;
    std::fs::remove_file(at.home.join("current"))?;
    symlink(at.home.join("gen30"), at.home.join("current"))?;
    let path = [at.near.clone(), at.old.clone()];
    let shown = (at.bound.as_slice(), at.home.as_path());
    let said = other("node", (&path, &path), shown);
    assert_eq!(said, Some((at.near.join("node"), at.old.join("node"))));
    // Nothing is linked to what is not shown.
    assert!(folder_links(&at.bound, &at.bound, &at.home).is_empty());
    Ok(())
}

#[test]
fn the_path_keeps_the_operators_order() {
    let dir = |name: &str| PathBuf::from(format!("/made/{name}"));
    let got = ordered(
        &[dir("a"), dir("b"), dir("c"), dir("d")],
        &[dir("c"), dir("x"), dir("a")],
    );
    assert_eq!(got, [dir("c"), dir("a"), dir("b"), dir("d")]);
}

/// Whether a command starts when the binds are these and `links` is asked
/// for.
fn starts(
    links: &[(PathBuf, PathBuf)],
    (tree, kb): (&Path, &Path),
    (bind, read, outputs): (&[PathBuf], &[PathBuf], &[PathBuf]),
) -> std::io::Result<bool> {
    let tools = Tools {
        bind: bind.to_vec(),
        links: links.to_vec(),
        ..Tools::default()
    };
    let more = Folders {
        read: read.to_vec(),
        ..Folders::default()
    };
    let argv = ["/bin/true".to_owned()];
    let out = sandboxed(&Spec {
        tree,
        kb,
        write: false,
        network: false,
        more: &more,
        outputs,
        tools: &tools,
        cwd: tree,
        env: &[],
        argv: &argv,
    })
    .output()?;
    Ok(out.status.success())
}

/// Something bound at a path that goes through a link has made a folder of
/// it: the link is left out and the command still starts.
#[test]
fn a_bind_below_a_link_costs_the_link_and_not_the_command() -> TestResult {
    if !available() {
        return Ok(());
    }
    let at = machine("below")?;
    std::fs::create_dir_all(at.home.join("gen24/work/.writfold"))?;
    let links = [(at.home.join("current"), at.home.join("gen24"))];
    let tree = at.tree.as_path();
    let through = at.home.join("current/bin");
    let work = at.home.join("current/work");
    let one = std::slice::from_ref(&through);
    // A folder bound through a link is not the one that was judged, so
    // the command does not run (#1002); no session holds such a path, as
    // every root and folder is resolved.
    assert!(
        !starts(&links, (tree, tree), (one, &[], &[]))?,
        "a tool root"
    );
    assert!(starts(&links, (&work, &work), (&[], &[], &[]))?, "the tree");
    assert!(starts(&links, (tree, &work), (&[], &[], &[]))?, "the KB");
    assert!(!starts(&links, (tree, tree), (&[], one, &[]))?, "a folder");
    assert!(!starts(&links, (tree, tree), (&[], &[], one))?, "an output");
    // A link inside a bound folder.
    let around = std::slice::from_ref(&at.home);
    assert!(starts(&links, (tree, tree), (around, &[], &[]))?);
    Ok(())
}

/// Links that changed between reading and starting.
#[test]
fn a_link_that_changed_costs_at_most_the_link() -> TestResult {
    if !available() {
        return Ok(());
    }
    let at = machine("race")?;
    let current = at.home.join("current");
    let links = folder_links(&at.bound, &at.bound, &at.home);
    std::fs::remove_file(&current)?;
    assert_eq!(ran(&at, links.clone(), "echo ran")?, "ran\n");
    std::fs::create_dir_all(&current)?;
    assert_eq!(ran(&at, links, "echo ran")?, "ran\n");
    // Read twice while it moved, and one below another.
    let torn = vec![
        (current.clone(), at.home.join("gen24")),
        (current.clone(), at.home.join("gen30")),
        (current.join("bin"), at.home.join("old")),
        (PathBuf::from("/etc/made-link"), at.home.join("gen24")),
    ];
    assert_eq!(ran(&at, torn, "echo ran")?, "ran\n");
    Ok(())
}

/// A declared root is resolved before it is kept, so it is never bound
/// through a link.
#[test]
fn a_declared_root_is_kept_resolved() -> TestResult {
    let at = machine("declared")?;
    let declared = crate::roots::Declared {
        tools: vec!["~/current/bin".into()],
        ..Default::default()
    };
    let roots = Roots::resolve(&declared, &at.home, &at.tree)?;
    assert_eq!(roots.bind, [at.home.join("gen24/bin")]);
    Ok(())
}

/// Every link of a large folder is followed, whatever order it is read in.
#[test]
fn a_folder_of_three_thousand_programs_keeps_its_link() -> TestResult {
    let at = machine("many")?;
    let many = at.home.join("many");
    std::fs::create_dir_all(&many)?;
    script(&at.home.join("gen24/bin/tool"), "t")?;
    for n in 0..3000 {
        symlink(at.home.join("gen24/bin/tool"), many.join(format!("t{n}")))?;
    }
    symlink(at.home.join("current/bin/tool"), many.join("through"))?;
    let path = [many.clone()];
    let bound = [many, at.home.join("gen24/bin")];
    let want = [(at.home.join("current"), at.home.join("gen24"))];
    for _ in 0..2 {
        let began = std::time::Instant::now();
        assert_eq!(folder_links(&path, &bound, &at.home), want);
        println!("3000 links: {:?}", began.elapsed());
    }
    Ok(())
}

/// What was found in a folder is kept until the folder changes; where a link
/// leads is read every time.
#[test]
fn a_kept_look_follows_a_link_that_moved_and_a_program_that_was_added() -> TestResult {
    let at = machine("kept")?;
    script(&at.home.join("gen30/bin/node"), "30")?;
    let path = [at.near.clone()];
    let bound = [
        at.near.clone(),
        at.home.join("gen24/bin"),
        at.home.join("gen30/bin"),
    ];
    let current = (at.home.join("current"), at.home.join("gen24"));
    assert_eq!(
        folder_links(&path, &bound, &at.home),
        std::slice::from_ref(&current)
    );
    std::fs::remove_file(&current.0)?;
    symlink(at.home.join("gen30"), &current.0)?;
    let moved = (current.0.clone(), at.home.join("gen30"));
    assert_eq!(
        folder_links(&path, &bound, &at.home),
        std::slice::from_ref(&moved)
    );
    symlink(at.home.join("gen24"), at.home.join("other"))?;
    // Past the file system's clock tick, so the folder's time moves.
    std::thread::sleep(std::time::Duration::from_millis(20));
    symlink(at.home.join("other/bin/node"), at.near.join("node24"))?;
    let added = (at.home.join("other"), at.home.join("gen24"));
    assert_eq!(folder_links(&path, &bound, &at.home), [moved, added]);
    Ok(())
}

/// A named library that is a link to the file beside it is bound as that
/// file, under the link's name (#1112, #1002).
#[test]
fn a_librarys_link_beside_its_file_is_bound_under_its_own_name() -> TestResult {
    if !available() {
        return Ok(());
    }
    let at = machine("library")?;
    let lib = at.home.join("gen24/lib");
    std::fs::create_dir_all(&lib)?;
    std::fs::write(lib.join("libx.so.1.2"), "the library")?;
    symlink("libx.so.1.2", lib.join("libx.so.1"))?;
    let named = [lib.join("libx.so.1")];
    let tools = Tools {
        bind: named.to_vec(),
        ..Tools::default()
    };
    let argv = ["/bin/cat".to_owned(), named[0].display().to_string()];
    let out = sandboxed(&Spec {
        tree: &at.tree,
        kb: &at.tree,
        write: false,
        network: false,
        more: &Folders::default(),
        outputs: &[],
        tools: &tools,
        cwd: &at.tree,
        env: &[],
        argv: &argv,
    })
    .output()?;
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "the library",
        "{out:?}"
    );
    Ok(())
}

/// The sandbox asks the same of a link as the host that names it: both a
/// library's names. One that leads to another file is not bound through.
#[test]
fn a_link_to_a_file_with_no_librarys_name_is_not_bound_through() -> TestResult {
    if !available() {
        return Ok(());
    }
    let at = machine("not-a-library")?;
    let lib = at.home.join("gen24/lib");
    std::fs::create_dir_all(&lib)?;
    std::fs::write(lib.join(".npmrc"), "kept")?;
    symlink(".npmrc", lib.join("libx.so.1"))?;
    let tools = Tools {
        bind: vec![lib.join("libx.so.1")],
        ..Tools::default()
    };
    let argv = ["/bin/cat".to_owned(), tools.bind[0].display().to_string()];
    let out = sandboxed(&Spec {
        tree: &at.tree,
        kb: &at.tree,
        write: false,
        network: false,
        more: &Folders::default(),
        outputs: &[],
        tools: &tools,
        cwd: &at.tree,
        env: &[],
        argv: &argv,
    })
    .output()?;
    assert_eq!(out.status.code(), Some(126), "{out:?}");
    assert!(out.stdout.is_empty(), "{out:?}");
    Ok(())
}
