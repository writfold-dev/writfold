//! A link swapped in between the judgement and the opening leads nowhere.
use super::*;
use std::os::unix::fs::symlink;
use writfold_harness::id::CallId;
use writfold_harness::tool::{Kind, Status};
use writfold_harness::wants::Want;

type TestResult = Result<(), String>;

fn said(why: std::io::Error) -> String {
    why.to_string()
}

fn call(tool: &str, kind: Kind, subject: &Path, args: &str) -> Call {
    Call {
        net: false,
        shows: Vec::new(),
        commit: None,
        id: CallId(1),
        agent: AgentId::MAIN,
        tool: tool.into(),
        kind,
        subject: subject.display().to_string(),
        args: args.into(),
    }
}

/// What `permit` holds for `act` on exactly `real`.
fn holds(act: Act, real: &Path) -> Allowed {
    let mut allowed = Allowed::host(Vec::new());
    allowed.held.push(Want::new(act, At::Beyond, parts(real)));
    allowed
}

#[test]
fn a_link_swapped_in_after_the_judgement_is_not_followed() -> TestResult {
    let dir = writfold_runtime::testdir::Dir::new("beyond-swap").map_err(said)?;
    let root = std::fs::canonicalize(&dir).map_err(said)?;
    let (tree, judged, other) = (root.join("tree"), root.join("judged"), root.join("other"));
    for folder in [&tree, &judged, &other] {
        std::fs::create_dir(folder).map_err(said)?;
    }
    let (file, secret) = (judged.join("f"), other.join("f"));
    std::fs::write(&file, "one\n").map_err(said)?;
    std::fs::write(&secret, "secret\n").map_err(said)?;
    let read = crate::tools::Read {
        pictures: Default::default(),
        work: Default::default(),
        tree: tree.clone(),
        kb: tree.clone(),
        trees: Default::default(),
        seen: Default::default(),
        retained: Default::default(),
        pins: Default::default(),
    };
    let wanted = call("read", Kind::Read, &file, "");
    let run = |allowed: &Allowed| crate::tools::tried(&read, &wanted, allowed, &mut |_| {});
    assert_eq!(run(&holds(Act::Read, &file)).status, Status::Ok);
    // The judged folder becomes a link to another one.
    std::fs::rename(&judged, root.join("gone")).map_err(said)?;
    symlink(&other, &judged).map_err(said)?;
    let done = run(&holds(Act::Read, &file));
    assert!(
        done.status == Status::Error && !done.text.contains("secret"),
        "{}",
        done.text
    );
    // Nor when the swap comes between the resolving and the opening.
    assert!(open(&file).is_err());
    assert!(
        folder_of(
            &writfold_harness::claim::Claimed::unchecked(writfold_harness::wants::Act::Write),
            &judged.join("new")
        )
        .is_err()
    );
    let edit = crate::tools::Edit {
        work: Default::default(),
        tree: tree.clone(),
        trees: Default::default(),
        kb: tree,
        seen: Default::default(),
        undo: Default::default(),
    };
    let new = call(
        "edit",
        Kind::Write,
        &judged.join("new"),
        r#"{"create":"x"}"#,
    );
    let done = crate::tools::tried(
        &edit,
        &new,
        &holds(Act::Write, &judged.join("new")),
        &mut |_| {},
    );
    assert_eq!(done.status, Status::Error, "{}", done.text);
    assert!(!other.join("new").exists());
    Ok(())
}

/// What is a command's to read is placed as a file is: a reserved place
/// beyond the trees is not held for being reserved.
#[test]
fn a_commands_read_folder_beyond_the_tree_is_judged_as_a_read() -> TestResult {
    let dir = writfold_runtime::testdir::Dir::new("beyond-run").map_err(said)?;
    let root = std::fs::canonicalize(&dir).map_err(said)?;
    let (tree, theirs) = (root.join("tree"), root.join("other/.git"));
    for folder in [&tree, &theirs] {
        std::fs::create_dir_all(folder).map_err(said)?;
    }
    let (work, trees, roots) = (Default::default(), Default::default(), Default::default());
    let paths = crate::tools::effects::places::Paths {
        tree: &tree,
        kb: &tree,
        work: &work,
        trees: &trees,
        roots: &roots,
        home: None,
    };
    let mut wanted = call("run", Kind::Shell, Path::new("ls"), "{}");
    wanted.shows = vec![writfold_harness::event::Shown {
        path: theirs.display().to_string(),
        write: false,
        signin: false,
        place: crate::work::place(
            &theirs,
            crate::work::Session {
                tree: &tree,
                kb: &tree,
                home: None,
                roots: &Default::default(),
            },
        ),
        repos: 0,
        own: false,
    }];
    let wants = crate::tools::effects::run(AgentId::MAIN, &wanted, &paths)?;
    let read = (wants.must.iter()).find(|want| want.act == Act::Read);
    assert_eq!(read.map(|want| want.at), Some(At::Beyond));
    Ok(())
}

#[test]
fn a_pipe_beyond_the_trees_is_refused_unopened() -> TestResult {
    let dir = writfold_runtime::testdir::Dir::new("beyond-pipe").map_err(|why| why.to_string())?;
    let pipe = std::fs::canonicalize(dir.path())
        .map_err(said)?
        .join("pipe");
    let mode = rustix::fs::Mode::RUSR | rustix::fs::Mode::WUSR;
    rustix::fs::mkfifoat(rustix::fs::CWD, &pipe, mode).map_err(|why| why.to_string())?;
    // A writer waits until the pipe is opened to be read.
    let (send, joined) = std::sync::mpsc::channel();
    let at = pipe.clone();
    std::thread::spawn(move || send.send(File::options().write(true).open(at).map(drop)));
    assert_eq!(open(&pipe).err().as_deref(), Some("not a regular file"));
    let waits = joined.recv_timeout(std::time::Duration::from_millis(300));
    assert!(waits.is_err(), "the pipe was opened");
    let reader = rustix::fs::open(
        &pipe,
        OFlags::RDONLY | OFlags::NONBLOCK,
        rustix::fs::Mode::empty(),
    );
    reader.map_err(|why| why.to_string())?;
    Ok(())
}
