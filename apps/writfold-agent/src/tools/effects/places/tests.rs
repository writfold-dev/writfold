use super::*;
use std::os::unix::fs::symlink;
use writfold_runtime::testdir::Dir;

type TestResult = Result<(), String>;

#[test]
fn a_path_is_placed_where_its_links_lead() -> TestResult {
    let said = |why: std::io::Error| why.to_string();
    let guard = Dir::new("places").map_err(said)?;
    let root = std::fs::canonicalize(&guard).map_err(said)?;
    let (tree, home) = (root.join("tree"), root.join("home"));
    let child = tree.join(".git/writfold/trees/s-1");
    for folder in [
        &child,
        &tree.join("in"),
        &home.join(".ssh"),
        &root.join("out"),
    ] {
        std::fs::create_dir_all(folder).map_err(said)?;
    }
    symlink(root.join("out"), tree.join("away")).map_err(said)?;
    symlink(home.join(".ssh"), tree.join("keys")).map_err(said)?;
    symlink(root.join("nowhere"), tree.join("dangling")).map_err(said)?;
    let (work, trees, roots) = (Folders::default(), Trees::default(), Shared::default());
    let paths = Paths {
        tree: &tree,
        kb: &tree,
        work: &work,
        trees: &trees,
        roots: &roots,
        home: Some(&home),
    };
    let at = |path: &str| paths.path(AgentId::MAIN, path).0;
    for (path, place) in [
        ("in/new", At::Tree),
        (".git/config", At::Reserved),
        ("in/.writfold/harness.toml", At::Reserved),
        ("away/there", At::Beyond),
        ("../out", At::Beyond),
        ("keys/id", At::Guarded),
        ("~/.ssh", At::Guarded),
        ("dangling", At::Guarded),
        ("gone/../../out", At::Guarded),
        ("/", At::Guarded),
    ] {
        assert_eq!(at(path), place, "{path}");
    }
    assert_eq!(at(&home.display().to_string()), At::Guarded);
    // A child's tree lies under `.git`: only what is below it counts.
    assert_eq!(place(paths, &child, "a.rs").map(|at| at.0), Some(At::Tree));
    Ok(())
}
