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

/// A temporary home with the operator's folder in it, and a tree beside it.
struct Own {
    _guard: Dir,
    tree: PathBuf,
    home: PathBuf,
}

fn own() -> Result<Own, String> {
    let said = |why: std::io::Error| why.to_string();
    let guard = Dir::new("places-own").map_err(said)?;
    let root = std::fs::canonicalize(&guard).map_err(said)?;
    let (tree, home) = (root.join("tree"), root.join("home"));
    let folder = home.join(".config/writfold");
    for folder in [&tree, &folder] {
        std::fs::create_dir_all(folder).map_err(said)?;
    }
    for file in ["harness.toml", "auth.json"] {
        std::fs::write(folder.join(file), "x\n").map_err(said)?;
    }
    std::fs::write(home.join(".bashrc"), "x\n").map_err(said)?;
    std::fs::hard_link(folder.join("auth.json"), root.join("tree/copy")).map_err(said)?;
    Ok(Own {
        _guard: guard,
        tree,
        home,
    })
}

#[test]
fn writfolds_own_folder_and_process_are_kept() -> TestResult {
    let own = own()?;
    let (work, trees, roots) = (Folders::default(), Trees::default(), Shared::default());
    let paths = Paths {
        tree: &own.tree,
        kb: &own.tree,
        work: &work,
        trees: &trees,
        roots: &roots,
        home: Some(&own.home),
    };
    let at = |path: &str| paths.path(AgentId::MAIN, path).0;
    // No tool writes it; reading it is asked.
    for path in [
        "~/.config/writfold/harness.toml",
        "~/.config/writfold/new",
        "~/.config/writfold",
    ] {
        assert_eq!(at(path), At::Reserved, "{path}");
    }
    // A folder that holds it is judged as any such folder: a command that
    // writes it finds the operator's folder read-only.
    assert_eq!(at("~/.config"), At::Guarded);
    assert_eq!(at(&own.home.display().to_string()), At::Guarded);
    let read = |path: &str| paths.reading(AgentId::MAIN, path).0;
    assert_eq!(read("~/.config/writfold/harness.toml"), At::Guarded);
    // The sign-in by any name, and this process, are opened by no file tool.
    let pid = format!("/proc/{}/maps", std::process::id());
    for path in [
        "~/.config/writfold/auth.json",
        "copy",
        "/proc/self/environ",
        "/proc/thread-self/environ",
        pid.as_str(),
    ] {
        assert!(paths.barred(AgentId::MAIN, path).is_some(), "{path}");
    }
    assert_eq!(
        paths.barred(AgentId::MAIN, "~/.config/writfold/harness.toml"),
        None
    );
    // A file lies where the folder its box names lies.
    assert_eq!(at("~/.bashrc"), At::Guarded);
    for path in ["/proc/cpuinfo", "/sys/kernel", "/dev/null"] {
        assert_eq!(read(path), At::Guarded, "{path}");
    }
    Ok(())
}

/// A folder that holds the operator's folder where no sandbox can keep it:
/// deeper than its own entries, or by a link the command could replace.
#[test]
fn a_folder_that_cannot_keep_writfolds_own_is_not_written() -> TestResult {
    let said = |why: std::io::Error| why.to_string();
    let own = own()?;
    let root = own.home.parent().ok_or("no parent")?;
    let config = own.home.join(".config");
    let dotfiles = root.join("dotfiles");
    std::fs::create_dir_all(dotfiles.join("deep")).map_err(said)?;
    std::fs::rename(config.join("writfold"), dotfiles.join("deep/writfold")).map_err(said)?;
    symlink(dotfiles.join("deep/writfold"), config.join("writfold")).map_err(said)?;
    let (work, trees, roots) = (Folders::default(), Trees::default(), Shared::default());
    let paths = Paths {
        tree: &own.tree,
        kb: &own.tree,
        work: &work,
        trees: &trees,
        roots: &roots,
        home: Some(&own.home),
    };
    let at = |path: &std::path::Path| paths.path(AgentId::MAIN, &path.display().to_string()).0;
    assert_eq!(at(&config), At::Reserved, "the link could be replaced");
    assert_eq!(at(&dotfiles), At::Reserved, "it lies deeper");
    assert_eq!(
        at(&dotfiles.join("deep")),
        At::Guarded,
        "kept read-only there"
    );
    Ok(())
}

/// Every link on the way counts, not only the last name; a work folder is
/// not refused for one, and the session says it once.
#[test]
fn a_link_on_the_way_to_writfolds_own_is_not_written_and_is_said() -> TestResult {
    let said = |why: std::io::Error| why.to_string();
    let own = own()?;
    let root = own.home.parent().ok_or("no parent")?;
    let (config, a, b) = (own.home.join(".config"), root.join("a"), root.join("b"));
    std::fs::create_dir_all(&a).map_err(said)?;
    std::fs::create_dir_all(&b).map_err(said)?;
    std::fs::rename(&config, b.join("config")).map_err(said)?;
    symlink(b.join("config"), a.join("config")).map_err(said)?;
    symlink(a.join("config"), &config).map_err(said)?;
    let home = Some(own.home.as_path());
    assert!(crate::roots::own::written(&a, home), "a middle link");
    assert!(!crate::roots::own::taken(&a, home), "as a work folder");
    let line = crate::roots::own::linked(std::slice::from_ref(&a), home).ok_or("no line")?;
    assert!(
        line.ends_with(&a.join("config").display().to_string()),
        "{line}"
    );
    assert_eq!(line.lines().count(), 1);
    assert_eq!(
        crate::roots::own::linked(std::slice::from_ref(&own.tree), home),
        None
    );
    Ok(())
}

/// The operator may name such a folder as a work folder and is told; a yes
/// on a box may not.
#[test]
fn only_a_folder_the_operator_names_may_hold_such_a_link() -> TestResult {
    let said = |why: std::io::Error| why.to_string();
    let own = own()?;
    let root = own.home.parent().ok_or("no parent")?;
    let dotfiles = root.join("dotfiles");
    let config = own.home.join(".config");
    std::fs::create_dir_all(&dotfiles).map_err(said)?;
    std::fs::rename(&config, root.join("config")).map_err(said)?;
    symlink(root.join("config"), dotfiles.join("config")).map_err(said)?;
    symlink(dotfiles.join("config"), &config).map_err(said)?;
    let roots = Shared::default().now();
    let session = crate::work::Session {
        tree: &own.tree,
        kb: &own.tree,
        home: Some(&own.home),
        roots: &roots,
    };
    let named = dotfiles.display().to_string();
    let ask = crate::work::typed(&named, session)?;
    let said_in = |contained| crate::work::linked(&ask, session, contained);
    assert!(said_in(true).is_some());
    assert_eq!(said_in(false), None);
    let args = format!(r#"{{"write":["{named}"]}}"#);
    let shown = crate::tools::run::folders::shown(&args, session);
    assert!(shown.first().ok_or("not shown")?.place.reserved);
    Ok(())
}

#[test]
fn no_session_starts_with_its_tree_in_writfolds_own_unless_commands_run_free() -> TestResult {
    let own = own()?;
    let folder = own.home.join(".config/writfold");
    let inside = folder.join("project");
    std::fs::create_dir_all(&inside).map_err(|why| why.to_string())?;
    let start = |tree: &PathBuf, words| crate::start::own_tree(tree, &own.home, words);
    for tree in [&folder, &inside] {
        for words in [(false, false), (false, true), (true, true)] {
            let why = start(tree, words).err().ok_or("it started")?;
            assert!(why.contains("Writfold's own folder") && why.lines().count() == 1);
        }
        start(tree, (true, false))?;
    }
    for tree in [&own.tree, &own.home.join(".config")] {
        start(tree, (false, false))?;
    }
    Ok(())
}
