use super::super::sandbox::{Folders, Spec, Tools, available, command_keeping};
use super::*;

type TestResult = Result<(), String>;

fn said(why: std::io::Error) -> String {
    why.to_string()
}

/// Every path of up to four parts, each `a` or `b`.
fn paths() -> Vec<PathBuf> {
    let mut all = vec![PathBuf::from("/")];
    let mut last = all.clone();
    for _ in 0..4 {
        last = (last.iter())
            .flat_map(|at| ["a", "b"].map(|name| at.join(name)))
            .collect();
        all.extend(last.iter().cloned());
    }
    all
}

#[test]
fn what_is_pinned_is_strictly_below_the_holder_and_above_writfolds_own() {
    let parts = |path: &Path| path.components().count();
    for holder in paths() {
        for own in paths() {
            let found = between(&holder, &own);
            for folder in &found {
                assert!(folder.starts_with(&holder) && *folder != holder);
                assert!(own.starts_with(folder) && *folder != own);
            }
            let expected = match own.starts_with(&holder) && own != holder {
                true => parts(&own).saturating_sub(parts(&holder)).saturating_sub(1),
                false => 0,
            };
            assert_eq!(found.len(), expected, "{holder:?} {own:?}");
        }
    }
}

#[test]
fn every_link_on_the_way_is_found_where_it_lies() -> TestResult {
    let dir = crate::testdir::Dir::new("contain-links").map_err(said)?;
    let root = std::fs::canonicalize(&dir).map_err(said)?;
    for folder in ["home", "a", "b/config/writfold"] {
        std::fs::create_dir_all(root.join(folder)).map_err(said)?;
    }
    let link = |to: PathBuf, at: &str| std::os::unix::fs::symlink(to, root.join(at)).map_err(said);
    link(root.join("a/config"), "home/.config")?;
    link("../b/config".into(), "a/config")?;
    let found = links(&root.join("home/.config/writfold"));
    assert_eq!(found, [root.join("home/.config"), root.join("a/config")]);
    Ok(())
}

/// What a case binds: its tree, whether the command writes it, the folders
/// beside it and the gate's outputs, each from the case's home folder.
#[derive(Clone, Copy)]
struct Case {
    name: &'static str,
    tree: &'static str,
    tree_written: bool,
    write: &'static [&'static str],
    work: &'static [&'static str],
    outputs: &'static [&'static str],
    own: &'static str,
    /// The outermost folder the command may write that holds `own`.
    holder: &'static str,
}

impl Case {
    fn writes(&self) -> bool {
        self.tree_written || !self.write.is_empty() || !self.outputs.is_empty()
    }
}

const PLAIN: Case = Case {
    name: "",
    tree: "tree",
    tree_written: false,
    write: &[],
    work: &[],
    outputs: &[],
    own: "",
    holder: "",
};

const CASES: [Case; 10] = [
    Case {
        name: "the tree is inside Writfold's own",
        tree: "config/writfold/project",
        tree_written: true,
        own: "config/writfold",
        holder: "config/writfold/project",
        ..PLAIN
    },
    Case {
        name: "a tree it may only read",
        own: "tree/dots/config/writfold",
        holder: "tree",
        ..PLAIN
    },
    Case {
        name: "the tree",
        tree_written: true,
        own: "tree/dots/config/writfold",
        holder: "tree",
        ..PLAIN
    },
    Case {
        name: "a work folder",
        tree_written: true,
        work: &["work"],
        own: "work/dots/config/writfold",
        holder: "work",
        ..PLAIN
    },
    Case {
        name: "a folder to write",
        write: &["extra"],
        own: "extra/dots/config/writfold",
        holder: "extra",
        ..PLAIN
    },
    Case {
        name: "a gate's output",
        outputs: &["tree/dots"],
        own: "tree/dots/config/writfold",
        holder: "tree/dots",
        ..PLAIN
    },
    Case {
        name: "one folder inside another",
        write: &["extra", "extra/dots"],
        own: "extra/dots/config/writfold",
        holder: "extra",
        ..PLAIN
    },
    Case {
        name: "the tree is Writfold's own",
        tree: "config/writfold",
        tree_written: true,
        own: "config/writfold",
        holder: "config/writfold",
        ..PLAIN
    },
    Case {
        name: "a folder to write is Writfold's own",
        write: &["config/writfold"],
        own: "config/writfold",
        holder: "config/writfold",
        ..PLAIN
    },
    Case {
        name: "a gate's output is Writfold's own",
        outputs: &["tree/writfold"],
        own: "tree/writfold",
        holder: "tree/writfold",
        ..PLAIN
    },
];

/// The folders of one case on disk, and what a sandbox of them binds.
struct Made {
    _guard: crate::testdir::Dir,
    home: PathBuf,
    own: PathBuf,
    holder: PathBuf,
    tree: PathBuf,
    folders: Folders,
    outputs: Vec<PathBuf>,
    written: bool,
}

const FILES: [&str; 4] = [
    "auth.json",
    "auth.json.bak",
    ".auth.json.1.tmp",
    "harness.toml",
];

fn made(case: &Case) -> Result<Made, String> {
    let guard = crate::testdir::Dir::new("contain-own").map_err(said)?;
    let home = std::fs::canonicalize(&guard).map_err(said)?.join("home");
    let at = |names: &[&str]| -> Vec<PathBuf> { names.iter().map(|n| home.join(n)).collect() };
    let (tree, own, holder) = (
        home.join(case.tree),
        home.join(case.own),
        home.join(case.holder),
    );
    let kept = holder.join("dots/.git");
    let all = [at(case.write), at(case.work), at(case.outputs)].concat();
    for folder in all.iter().chain([&tree, &own, &kept]) {
        std::fs::create_dir_all(folder).map_err(said)?;
    }
    for name in FILES {
        std::fs::write(own.join(name), "kept").map_err(said)?;
    }
    let folders = Folders {
        write: at(case.write),
        work: at(case.work),
        keep: vec![kept],
        ..Folders::default()
    };
    Ok(Made {
        outputs: at(case.outputs),
        written: case.tree_written,
        _guard: guard,
        home,
        own,
        holder,
        tree,
        folders,
    })
}

impl Made {
    fn command(&self, script: &str) -> Command {
        let argv = ["sh".to_owned(), "-c".to_owned(), script.to_owned()];
        let spec = Spec {
            tree: &self.tree,
            kb: &self.tree,
            write: self.written,
            network: false,
            more: &self.folders,
            outputs: &self.outputs,
            tools: &Tools::default(),
            cwd: &self.tree,
            env: &[],
            argv: &argv,
        };
        command_keeping(&spec, std::slice::from_ref(&self.own))
    }

    fn printed(&self, script: &str) -> Result<String, String> {
        let out = self.command(script).output().map_err(said)?;
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    /// The folders strictly between the holder and Writfold's own.
    fn above(&self) -> Vec<PathBuf> {
        (self.own.ancestors().skip(1))
            .take_while(|at| at.starts_with(&self.holder) && **at != self.holder)
            .map(Path::to_owned)
            .collect()
    }
}

/// Every writable bind is a folder of the call, or lies strictly inside one,
/// and each folder above Writfold's own that the command may write is bound.
/// Needs no bubblewrap.
#[test]
fn no_bind_names_a_folder_above_what_the_command_was_given() -> TestResult {
    for case in &CASES {
        let made = made(case)?;
        let cmd = made.command("true");
        let args: Vec<PathBuf> = cmd.get_args().map(PathBuf::from).collect();
        let mut given = vec![made.tree.clone()];
        given.extend([&made.folders.write[..], &made.folders.work, &made.outputs].concat());
        for pair in args
            .windows(2)
            .filter(|pair| pair[0] == Path::new("--bind"))
        {
            let inside = given.iter().any(|at| pair[1].starts_with(at));
            assert!(inside, "{}: {:?} is bound", case.name, pair[1]);
        }
        for folder in made.above().into_iter().filter(|_| case.writes()) {
            let pin = args.windows(2).any(|pair| pair[1] == folder);
            assert!(pin, "{}: {folder:?}", case.name);
        }
    }
    Ok(())
}

#[test]
fn a_contained_command_finds_writfolds_own_empty_and_in_place() -> TestResult {
    if !available() {
        return Ok(());
    }
    for case in &CASES {
        let made = made(case)?;
        let (own, home, holder) = (
            made.own.display(),
            made.home.display(),
            made.holder.display(),
        );
        let mut script = String::new();
        for folder in made.above() {
            let folder = folder.display();
            script.push_str(&format!("mv {folder} {folder}.other && echo moved; "));
        }
        script.push_str(&format!(
            "cd /; ls -A {own}; cat {own}/*; echo x > {own}/harness.toml && echo wrote; \
             touch /writfold-probe && echo root; touch {home}/probe; \
             echo ok > {holder}/beside && echo beside"
        ));
        // A gate's output is writable as a whole, what is kept in it too.
        if case.outputs.is_empty() {
            script.push_str(&format!("; echo x > {holder}/dots/.git/x && echo git"));
        }
        let beside = if case.writes() && !made.holder.starts_with(&made.own) {
            "beside\n"
        } else {
            ""
        };
        // A command that starts inside it finds an empty folder to start in.
        let start = match made.tree.strip_prefix(&made.own) {
            Ok(below) if !below.as_os_str().is_empty() => format!("{}\n", below.display()),
            _ => String::new(),
        };
        let expected = format!("{start}{beside}");
        assert_eq!(made.printed(&script)?, expected, "{}", case.name);
        for name in FILES {
            let kept = std::fs::read_to_string(made.own.join(name)).map_err(said)?;
            assert_eq!(kept, "kept", "{}: {name}", case.name);
        }
        assert!(!made.home.join("probe").exists(), "{}", case.name);
    }
    Ok(())
}

/// A sign-in saved by rename while a command runs is not seen by it.
#[test]
fn a_sign_in_saved_during_a_command_is_not_uncovered() -> TestResult {
    if !available() {
        return Ok(());
    }
    let made = made(&CASES[4])?;
    let go = made.holder.join("go");
    let ready = made.holder.join("ready");
    let script = format!(
        "touch {}; while [ ! -e {} ]; do sleep 0.05; done; cat {2}/auth.json {2}/new; echo done",
        ready.display(),
        go.display(),
        made.own.display()
    );
    let child = (made
        .command(&script)
        .stdout(std::process::Stdio::piped())
        .spawn())
    .map_err(said)?;
    for _ in 0..200 {
        if ready.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    std::fs::write(made.own.join("new"), "token").map_err(said)?;
    std::fs::write(made.own.join("save"), "token").map_err(said)?;
    std::fs::rename(made.own.join("save"), made.own.join("auth.json")).map_err(said)?;
    std::fs::write(&go, "").map_err(said)?;
    let out = child.wait_with_output().map_err(said)?;
    assert_eq!(String::from_utf8_lossy(&out.stdout), "done\n");
    Ok(())
}

/// Holding a folder in place does not make a folder in it writable that the
/// command may only read.
#[test]
fn a_work_folder_in_a_held_folder_stays_read_only() -> TestResult {
    if !available() {
        return Ok(());
    }
    let mut made = made(&CASES[4])?;
    let work = made.holder.join("dots/w");
    std::fs::create_dir_all(&work).map_err(said)?;
    made.folders.work.push(work.clone());
    let script = format!("touch {}/x && echo wrote; echo done", work.display());
    assert_eq!(made.printed(&script)?, "done\n");
    Ok(())
}

/// In the hidden home, Writfold's folder is covered only where a bind would
/// show it, or something in it. Needs no bubblewrap.
#[test]
fn an_own_folder_that_is_not_shown_is_not_made_to_appear() -> TestResult {
    let dir = crate::testdir::Dir::new("contain-unseen").map_err(said)?;
    let home = std::fs::canonicalize(&dir).map_err(said)?;
    let own = home.join(".config/writfold");
    std::fs::create_dir_all(own.join("tool")).map_err(said)?;
    let covered = |bound: &[&str]| {
        let folders: Vec<PathBuf> = bound.iter().map(|name| home.join(name)).collect();
        let mut cmd = Command::new("bwrap");
        let shown = Shown {
            folders: &folders,
            hidden: Some(&home),
            cwd: &home,
        };
        cover(&mut cmd, std::slice::from_ref(&own), &shown);
        cmd.get_args().count() > 0
    };
    assert!(!covered(&["tree"]));
    for bound in [".config", ".config/writfold", ".config/writfold/tool", ""] {
        assert!(covered(&[bound]), "{bound:?}");
    }
    Ok(())
}

/// A repository the host keeps is held in place as Writfold's own folder is
/// (#1337), and a folder of Writfold's that is not there yet is made with
/// those above it, so that it can be (#1477). The arguments are looked at, so
/// this runs where there is no sandbox too.
#[test]
fn what_is_kept_deep_in_a_written_folder_is_held_from_the_top() -> TestResult {
    let dir = crate::testdir::Dir::new("contain-deep").map_err(said)?;
    let tree = std::fs::canonicalize(&dir).map_err(said)?.join("tree");
    let kept = tree.join("a/b/.git");
    std::fs::create_dir_all(&kept).map_err(said)?;
    let own = tree.join("x/y/z/writfold");
    let more = Folders {
        keep: vec![kept.clone()],
        ..Folders::default()
    };
    let argv = ["true".to_owned()];
    let spec = Spec {
        tree: &tree,
        kb: &tree,
        write: true,
        network: false,
        more: &more,
        outputs: &[],
        tools: &Tools::default(),
        cwd: &tree,
        env: &[],
        argv: &argv,
    };
    let made = command_keeping(&spec, std::slice::from_ref(&own));
    assert!(own.is_dir(), "not made");
    let args: Vec<PathBuf> = made.get_args().map(PathBuf::from).collect();
    let last = |flag: &str, at: &Path| {
        args.windows(3)
            .rposition(|three| three[0].to_string_lossy().starts_with(flag) && three[2] == at)
    };
    for held in ["a", "a/b", "x", "x/y", "x/y/z"] {
        let pin = last("--bind", &tree.join(held));
        assert!(pin.is_some(), "{held}: {args:?}");
        if held.starts_with('a') {
            assert!(pin < last("--ro-bind", &kept), "{held}: {args:?}");
        }
    }
    Ok(())
}

/// The same in a real sandbox: nothing is put at either path.
#[test]
fn a_contained_command_cannot_put_anything_at_a_deep_place() -> TestResult {
    if !available() {
        return Ok(());
    }
    let mut made = made(&CASES[4])?;
    made.own = made.holder.join("x/y/writfold");
    let kept = made.holder.join("a/b/.git");
    std::fs::create_dir_all(&kept).map_err(said)?;
    made.folders.keep = vec![kept.clone()];
    let holder = made.holder.display();
    let script = format!(
        "cd {holder}; for at in x x/y a a/b a/b/.git; do mv $at other 2>/dev/null && echo moved $at; done; \
         echo x > x/y/writfold/harness.toml; echo x > a/b/.git/config; echo done"
    );
    assert_eq!(made.printed(&script)?, "done\n");
    assert!(made.own.is_dir() && !made.own.join("harness.toml").exists());
    assert!(!kept.join("config").exists());
    Ok(())
}
