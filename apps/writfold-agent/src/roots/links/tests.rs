//! Two versions of one program: a command gets the one the operator's shell
//! does, or says which it got (#1112).
use super::*;
use std::os::unix::fs::{PermissionsExt, symlink};
use writfold_runtime::contain::{Folders, Spec, Tools};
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
