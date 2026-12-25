//! One row for each tool that acts. The row runs the act under a permit made
//! of what the tool itself declares, and then looks from outside: which
//! files changed, which programs the fake `PATH` recorded, and which local
//! servers were connected to. Each thing seen must be covered by a claim, by
//! its target or by what the row says that act also writes.
use crate::tools::{
    Commit, Deliver, Delivering, Edit, Publish, Report, Retained, Run, Web, Worktree,
    effects::Paths,
};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::{Read as _, Write as _};
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use writfold_harness::claim::{Claims, Judge};
use writfold_harness::id::{AgentId, CallId};
use writfold_harness::tool::{Allowed, Call, Kind, Status, Tool};
use writfold_harness::wants::{Act, At, Places, Want};
use writfold_runtime::testdir::{Dir, command};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// `tree` is the work tree and the KB; `beyond` is outside it; `bin` holds
/// the fake programs, which log to `log`.
struct World {
    _dir: Dir,
    root: PathBuf,
    tree: PathBuf,
    asked: Arc<Mutex<Vec<String>>>,
}

fn put(path: &Path, text: &str) -> TestResult {
    std::fs::create_dir_all(path.parent().ok_or("no folder")?)?;
    std::fs::write(path, text)?;
    Ok(())
}

fn program(path: &Path, script: &str) -> TestResult {
    put(path, script)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))?;
    Ok(())
}

/// Every file under `at`, with its bytes.
fn walk(at: &Path, found: &mut BTreeMap<PathBuf, Vec<u8>>) {
    for entry in std::fs::read_dir(at).into_iter().flatten().flatten() {
        let path = entry.path();
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            walk(&path, found);
        } else {
            let bytes = std::fs::read(&path).unwrap_or_default();
            found.insert(path, bytes);
        }
    }
}

impl World {
    fn new(name: &str) -> TestResult<Self> {
        let dir = Dir::new(&format!("claimed-{name}"))?;
        let root = std::fs::canonicalize(&dir)?;
        let tree = root.join("tree");
        put(&tree.join("README.md"), "demo\n")?;
        std::fs::create_dir_all(tree.join("inventory/assets"))?;
        std::fs::create_dir_all(root.join("beyond"))?;
        let world = World {
            _dir: dir,
            root,
            tree,
            asked: Arc::default(),
        };
        world.git(&["init", "-q", "-b", "main"])?;
        world.git(&["config", "user.name", "t"])?;
        world.git(&["config", "user.email", "t@example.invalid"])?;
        world.git(&["add", "-A"])?;
        world.git(&["commit", "-q", "-m", "fixture"])?;
        let log = world.root.join("log");
        let log = log.display();
        let real = String::from_utf8(
            command("sh")
                .args(["-c", "command -v git"])
                .output()?
                .stdout,
        )?;
        program(
            &world.root.join("bin/git"),
            &format!(
                "#!/bin/sh\necho git >> '{log}'\nexec '{}' \"$@\"\n",
                real.trim()
            ),
        )?;
        program(
            &world.root.join("bin/probe"),
            &format!("#!/bin/sh\necho probe >> '{log}'\necho \"$1\"\n"),
        )?;
        Ok(world)
    }

    fn git(&self, args: &[&str]) -> TestResult {
        let done = command("git")
            .arg("-C")
            .arg(&self.tree)
            .args(args)
            .output()?;
        if !done.status.success() {
            return Err(String::from_utf8_lossy(&done.stderr).into_owned().into());
        }
        Ok(())
    }

    fn env(&self) -> Vec<(OsString, OsString)> {
        let mut path = self.root.join("bin").into_os_string();
        path.push(":");
        path.push(std::env::var_os("PATH").unwrap_or_default());
        vec![
            ("PATH".into(), path),
            ("HOME".into(), self.root.join("home").into()),
            ("GIT_CONFIG_NOSYSTEM".into(), "1".into()),
        ]
    }

    fn files(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut found = BTreeMap::new();
        walk(&self.root, &mut found);
        found.remove(&self.root.join("log"));
        found
    }

    /// A server on this machine that answers every request with `reply` and
    /// records that `name` was asked.
    fn server(&self, name: &'static str, reply: String) -> TestResult<String> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let origin = format!("http://127.0.0.1:{}", listener.local_addr()?.port());
        let asked = Arc::clone(&self.asked);
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut head = [0u8; 2048];
                let read = stream.read(&mut head).unwrap_or(0);
                if let Ok(mut asked) = asked.lock() {
                    asked.push(name.to_owned());
                }
                let robots = head[..read].starts_with(b"GET /robots.txt");
                let reply = match robots {
                    true => "HTTP/1.1 404 X\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    false => reply.as_str(),
                };
                let _ = stream.write_all(reply.as_bytes());
            }
        });
        Ok(origin)
    }
}

/// What one row does and what may be seen of it.
struct Row<'a> {
    tool: &'a dyn Tool,
    call: Call,
    /// Said of the call for a claim it does not hold: a redirect's.
    judge: Judge,
    /// The claims, as `act place target`, `$R` being the world's folder.
    claims: &'a [&'a str],
    /// What a claim writes besides its own target, each a path of the world.
    also: &'a [&'a str],
    /// The programs and servers its claims cover.
    reaches: &'a [&'a str],
    /// Files that must be seen changed, so no row passes by doing nothing.
    changes: &'a [&'a str],
}

fn call(tool: &str, kind: Kind, subject: &str, args: &str) -> Call {
    Call {
        net: false,
        shows: Vec::new(),
        commit: None,
        id: CallId(1),
        agent: AgentId::MAIN,
        tool: tool.to_owned(),
        kind,
        subject: subject.to_owned(),
        args: args.to_owned(),
    }
}

/// A claim as the rows write it: `act place target`.
fn written(world: &World, want: &Want) -> String {
    let root = world.root.display().to_string();
    let name = (want.name.join("/"))
        .replace(&root, "$R")
        .replace(root.trim_start_matches('/'), "$R");
    let act = format!("{:?} {:?}", want.act, want.at).to_lowercase();
    format!("{act} {name}").trim_end().to_owned()
}

/// Whether a write the tool claimed names `file`.
fn targeted(world: &World, want: &Want, file: &Path) -> bool {
    if want.act != Act::Write {
        return false;
    }
    // A write of a tree with no name is the whole work tree.
    let named = match (want.at, want.name.is_empty()) {
        (At::Tree, true) => world.tree.clone(),
        _ => Path::new("/").join(want.name.iter().collect::<PathBuf>()),
    };
    // A write of the tree is never a write of Git's own files.
    let git = file.components().any(|part| part.as_os_str() == ".git");
    !git && file.starts_with(named)
}

fn check(world: &World, places: &dyn Places, row: Row<'_>) -> TestResult {
    check_as(world, places, row, (&[], ""))
}

/// [`check`] for a child, which lacks the acts of `without`: what it is
/// told holds `says`.
fn check_as(
    world: &World,
    places: &dyn Places,
    row: Row<'_>,
    (without, says): (&[Act], &str),
) -> TestResult {
    let wants = row.tool.effects(row.call.agent, &row.call, places)?;
    let mut held = wants.must;
    held.extend(wants.would);
    held.retain(|want| !without.contains(&want.act));
    let mut allowed = Allowed::host(held);
    allowed.judge = row.judge;
    allowed.agent = writfold_core::native::grants::Grants {
        read: true,
        write: true,
        shell: true,
        network: true,
        kb: true,
        gate: true,
        plan: true,
        skill: true,
        spawn: false,
        mail: false,
        deliver: true,
        publish: true,
        commit: true,
        ask: false,
    };
    allowed.agent.write = !without.contains(&Act::Write);
    allowed.agent.plan = !without.contains(&Act::Plan);
    allowed.open = row.call.kind == Kind::Shell;
    allowed.answered = true;
    let before = world.files();
    std::fs::write(world.root.join("log"), "")?;
    let claims = Claims::new(&row.call, &allowed, places);
    let out = row.tool.run(&row.call, &claims, &mut |_| {});
    assert_eq!(out.status, Status::Ok, "{}: {}", row.call.tool, out.text);
    assert!(out.text.contains(says), "{}: {}", row.call.tool, out.text);
    assert_eq!(claims.faults(), Vec::<String>::new(), "{}", row.call.tool);
    let claimed = claims.performed();
    let said: Vec<String> = claimed.iter().map(|want| written(world, want)).collect();
    assert_eq!(said, row.claims, "{}: {}", row.call.tool, out.text);

    let after = world.files();
    let changed: Vec<&PathBuf> = (before.keys().chain(after.keys()))
        .filter(|path| before.get(*path) != after.get(*path))
        .collect();
    let uncovered: Vec<&&PathBuf> = (changed.iter())
        .filter(|file| {
            let also = (row.also.iter()).any(|at| file.starts_with(world.root.join(at)));
            !also && !claimed.iter().any(|want| targeted(world, want, file))
        })
        .collect();
    assert!(
        uncovered.is_empty(),
        "{}: written and not claimed: {uncovered:?}",
        row.call.tool
    );
    for must in row.changes {
        let must = world.root.join(must);
        assert!(
            changed.iter().any(|file| file.starts_with(&must)),
            "{}: {must:?} is as it was: {changed:?}",
            row.call.tool
        );
    }
    let log = std::fs::read_to_string(world.root.join("log"))?;
    let mut reached: Vec<String> = log.lines().map(str::to_owned).collect();
    reached.extend(world.asked.lock().map_err(|why| why.to_string())?.drain(..));
    reached.sort();
    reached.dedup();
    assert_eq!(reached, row.reaches, "{}", row.call.tool);
    Ok(())
}

/// The classifier a session has, over this world.
struct Session {
    work: crate::work::Folders,
    trees: crate::trees::Trees,
    roots: crate::roots::Shared,
}

impl Session {
    fn places<'a>(&'a self, world: &'a World, home: &'a Path) -> Paths<'a> {
        Paths {
            tree: &world.tree,
            kb: &world.tree,
            work: &self.work,
            trees: &self.trees,
            roots: &self.roots,
            home: Some(home),
        }
    }
}

fn session() -> Session {
    Session {
        work: Default::default(),
        trees: Default::default(),
        roots: Default::default(),
    }
}

fn edit(world: &World) -> Edit {
    Edit {
        tree: world.tree.clone(),
        trees: Default::default(),
        work: Default::default(),
        kb: world.tree.clone(),
        seen: Default::default(),
    }
}

/// `create` and `edit`, in the tree and beyond it.
fn created_in_the_tree() -> TestResult {
    let world = World::new("create")?;
    let (session, home) = (session(), world.root.join("home"));
    let tool = edit(&world);
    let row = Row {
        tool: &tool,
        call: call("edit", Kind::Write, "sub/new.txt", r#"{"create":"one\n"}"#),
        judge: Judge::default(),
        claims: &["write tree $R/tree/sub/new.txt"],
        also: &[],
        reaches: &[],
        changes: &["tree/sub/new.txt"],
    };
    check(&world, &session.places(&world, &home), row)
}

fn written_beyond_the_trees() -> TestResult {
    let world = World::new("beyond")?;
    let (session, home) = (session(), world.root.join("home"));
    let tool = edit(&world);
    let file = world.root.join("beyond/new.txt");
    let subject = file.display().to_string();
    let row = Row {
        tool: &tool,
        call: call("edit", Kind::Write, &subject, r#"{"create":"one\n"}"#),
        judge: Judge::default(),
        claims: &["write beyond $R/beyond/new.txt"],
        also: &[],
        reaches: &[],
        changes: &["beyond/new.txt"],
    };
    check(&world, &session.places(&world, &home), row)
}

fn committed() -> TestResult {
    let world = World::new("commit")?;
    let (session, home) = (session(), world.root.join("home"));
    let tree = world.tree.clone();
    let tool = Commit::with_env(tree.clone(), tree, Default::default(), world.env());
    put(&world.tree.join("README.md"), "two\n")?;
    let args = r#"{"message":"Say two","paths":["README.md"]}"#;
    let mut asked = call("commit", Kind::Commit, "Say two", args);
    asked.commit = tool.planned(AgentId::MAIN, args).map(Box::new);
    let row = Row {
        tool: &tool,
        call: asked,
        judge: Judge::default(),
        claims: &["commit tree main"],
        also: &["tree/.git"],
        reaches: &["git"],
        changes: &["tree/.git/refs/heads/main"],
    };
    check(&world, &session.places(&world, &home), row)
}

fn a_worktree_added() -> TestResult {
    let world = World::new("worktree")?;
    let (session, home) = (session(), world.root.join("home"));
    let tool = Worktree {
        tree: world.tree.clone(),
        kb: world.tree.clone(),
        trees: Default::default(),
        work: Default::default(),
        roots: Default::default(),
        env: world.env(),
        bound: std::time::Duration::from_secs(30),
    };
    let path = world.root.join("wt");
    let args = serde_json::json!({"branch": "topic", "path": path}).to_string();
    let mut asked = call("worktree", Kind::Worktree, "topic", &args);
    asked.commit = tool.planned(AgentId::MAIN, &args).map(Box::new);
    let row = Row {
        tool: &tool,
        call: asked,
        judge: Judge::default(),
        claims: &["write beyond $R/wt"],
        // The branch and the worktree's entry, and its link back to them.
        also: &["tree/.git", "wt/.git"],
        reaches: &["git"],
        changes: &["wt/README.md", "tree/.git/refs/heads/topic"],
    };
    check(&world, &session.places(&world, &home), row)
}

/// A command run free, in `run`'s own words. What it does inside is the
/// sandbox's to hold and is not claimed, so its row covers the whole world.
fn command_row(name: &str, line: &str, also: &[&str], changes: &[&str]) -> TestResult {
    let world = World::new(name)?;
    let (session, home) = (session(), world.root.join("home"));
    let root = world.root.display().to_string();
    let line = line.replace("$R", &root);
    let tool = Run {
        work: Default::default(),
        trees: Default::default(),
        kb: world.tree.clone(),
        tree: world.tree.clone(),
        seen: Default::default(),
        retained: Retained {
            dir: Some(world.root.join("results")),
            journal: None,
        },
        stops: Default::default(),
        known: Default::default(),
        roots: Default::default(),
        session: "s1".into(),
    };
    let shown = line.replace(&root, "$R");
    let claims = [format!("run tree {shown}"), format!("run guarded {shown}")];
    let claims: Vec<&str> = claims.iter().map(String::as_str).collect();
    let row = Row {
        tool: &tool,
        call: call("run", Kind::Shell, &line, "{}"),
        judge: Judge::default(),
        claims: &claims,
        also,
        reaches: &["probe"],
        changes,
    };
    check(&world, &session.places(&world, &home), row)
}

fn a_command_run() -> TestResult {
    command_row(
        "run",
        "PATH=$R/bin:$PATH probe one > $R/beyond/out.txt",
        &["tree", "beyond"],
        &["beyond/out.txt"],
    )
}

/// What a tool cut is kept beside the session, as Writfold's own record:
/// no claim names it.
fn a_long_result_kept() -> TestResult {
    command_row(
        "retain",
        "PATH=$R/bin:$PATH probe one; seq 1 100000",
        &["results", "tree/.git"],
        &["results/1"],
    )
}

fn a_report_drafted() -> TestResult {
    let world = World::new("report")?;
    let (session, home) = (session(), world.root.join("home"));
    let tool = Report {
        kb: world.tree.clone(),
        cwd: world.tree.clone(),
        session: "s1".into(),
        clock: None,
        off: false,
    };
    let args = r#"{"about":"search","kind":"bug","title":"t","expected":"e","got":"g"}"#;
    let row = Row {
        tool: &tool,
        call: call("report", Kind::Report, "search · bug", args),
        judge: Judge::default(),
        claims: &["report tree"],
        // The drafts are in the KB's Git directory.
        also: &["tree/.git/writfold"],
        reaches: &[],
        changes: &["tree/.git/writfold"],
    };
    check(&world, &session.places(&world, &home), row)
}

/// A redirect to a second listed server: each origin is claimed before it is
/// asked.
fn a_page_fetched_through_a_redirect() -> TestResult {
    let world = World::new("web")?;
    let (session, home) = (session(), world.root.join("home"));
    let there = world.server(
        "there",
        "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 4\r\nConnection: close\r\n\r\npage".to_owned(),
    )?;
    let here = world.server(
        "here",
        format!("HTTP/1.1 302 X\r\nLocation: {there}/x\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
    )?;
    let tool = Web {
        allow: vec![here.clone(), there.clone()],
        project: None,
        store: world.root.join("store"),
        kb: world.root.join("beyond"),
        cwd: world.root.join("beyond"),
        clock: Some(1_800_000_000),
        timeout: 5,
        stops: Default::default(),
    };
    let claims = [
        format!("fetch beyond {here}"),
        format!("fetch beyond {there}"),
    ];
    let claims: Vec<&str> = claims.iter().map(String::as_str).collect();
    let row = Row {
        tool: &tool,
        call: call("web", Kind::Web, &format!("{here}/a"), ""),
        // The operator lists the second origin.
        judge: Judge::listing(&there),
        claims: &claims,
        // The fetched copy.
        also: &["store"],
        reaches: &["here", "there"],
        changes: &["store"],
    };
    check(&world, &session.places(&world, &home), row)
}

/// A worktree through `perform`, with the classifier's own word for where
/// the new folder lies: beside a repository directly under the home folder
/// it is guarded, in a work folder it is of the tree, else beyond.
#[test]
fn a_worktree_is_claimed_where_the_classifier_places_it() -> TestResult {
    for (name, place) in [
        ("under-home", "guarded"),
        ("in-work", "tree"),
        ("deeper", "beyond"),
    ] {
        let world = World::new(name)?;
        let session = session();
        let home = match place {
            "guarded" => world.root.clone(),
            _ => world.root.join("home"),
        };
        if place == "tree" {
            // As a session does with its own tree at its start, so the host
            // still runs Git in it.
            writfold_runtime::git::host::fence(&world.tree, true);
            session.work.set(&[world.root.display().to_string()]);
        }
        let places = session.places(&world, &home);
        let tool = Worktree {
            tree: world.tree.clone(),
            kb: world.tree.clone(),
            trees: Default::default(),
            work: Default::default(),
            roots: Default::default(),
            env: world.env(),
            bound: std::time::Duration::from_secs(30),
        };
        let path = world.root.join("wt");
        let args = serde_json::json!({"branch": "topic", "path": path}).to_string();
        let mut asked = call("worktree", Kind::Worktree, "topic", &args);
        asked.commit = tool.planned(AgentId::MAIN, &args).map(Box::new);
        let wants = tool.effects(AgentId::MAIN, &asked, &places)?;
        let said: Vec<String> = wants.must.iter().map(|one| written(&world, one)).collect();
        assert_eq!(
            said,
            [format!("write {place} $R/wt")],
            "{name}: {:?}",
            asked.commit
        );
        let allowed = Allowed::host(wants.must);
        let out = writfold_harness::tool::perform(&tool, &asked, (&allowed, &places), &mut |_| {});
        assert_eq!(out.status, Status::Ok, "{name}: {}", out.text);
        assert!(!out.text.contains("writfold:"), "{name}: {}", out.text);
        assert!(path.join("README.md").is_file(), "{name}");
    }
    Ok(())
}

fn a_gate_run() -> TestResult {
    let world = World::new("gate")?;
    let (session, home) = (session(), world.root.join("home"));
    let probe = world.root.join("bin/probe").display().to_string();
    put(
        &world.tree.join(".writfold/gates/unit.toml"),
        &format!(
            "schema = \"writfold-gate/1\"\nid = \"unit\"\nversion = 1\nclass = \"mechanical\"\nargv = [\"{probe}\", \"ran\"]\ntimeout_seconds = 30\nscope = [\"README.md\"]\n"
        ),
    )?;
    world.git(&["add", "-A"])?;
    world.git(&["commit", "-q", "-m", "gate"])?;
    let out = kb_verb(
        &world.tree,
        &[
            "checkpoint",
            "--new-run",
            "--project",
            "demo",
            "--task",
            "t",
            "--note",
            "n",
        ],
    );
    let run = (out.split_whitespace().nth(1)).ok_or(format!("no run: {out}"))?;
    let tool = crate::tools::Kb {
        kb: world.tree.clone(),
        cwd: world.tree.clone(),
        session: "s1".into(),
        trees: Default::default(),
        roots: Default::default(),
        stops: Default::default(),
    };
    let line = format!("gate run unit --run {run}");
    let row = Row {
        tool: &tool,
        call: call("kb", Kind::Kb, &line, ""),
        judge: Judge::default(),
        claims: &["gate tree unit", "run guarded unit"],
        // The receipt and what the KB keeps of it.
        also: &["tree/.git", "tree/.writfold", "tree/runs"],
        reaches: &["probe"],
        changes: &["tree"],
    };
    check(&world, &session.places(&world, &home), row)
}

/// An attached store `scratch`: an origin, a clone beside the tree, and its
/// declaration in the KB.
fn attach(world: &World) -> TestResult {
    let origin = world.root.join("origin");
    put(&origin.join("README.md"), "# Scratch\n")?;
    let at = |dir: &Path, args: &[&str]| -> TestResult {
        let done = command("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args(args)
            .output()?;
        match done.status.success() {
            true => Ok(()),
            false => Err(String::from_utf8_lossy(&done.stderr).into_owned().into()),
        }
    };
    at(&origin, &["init", "-q", "-b", "main"])?;
    at(&origin, &["add", "-A"])?;
    at(&origin, &["commit", "-q", "-m", "start"])?;
    let clone = world.root.join("clone").display().to_string();
    let url = format!("file://{}", origin.display());
    at(&world.root, &["clone", "-q", &url, &clone])?;
    put(
        &world.tree.join(".writfold/stores/scratch.toml"),
        &format!(
            "schema = \"writfold-store/1\"\nname = \"scratch\"\nurl = \"{url}\"\nrole = \"attached\"\npaths = [\"{clone}\"]\n"
        ),
    )?;
    world.git(&["add", "-A"])?;
    world.git(&["commit", "-q", "-m", "store"])
}

/// A page fetched with a store attached: filed and committed there by a
/// call that holds the writing of it, and left out of it by one that does
/// not, such as a child with no write right.
fn page_and_store(write: bool) -> TestResult {
    let world = World::new(if write { "filed" } else { "not-filed" })?;
    attach(&world)?;
    let (session, home) = (session(), world.root.join("home"));
    let here = world.server(
        "here",
        "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 4\r\nConnection: close\r\n\r\npage".to_owned(),
    )?;
    let tool = Web {
        allow: vec![here.clone()],
        project: None,
        store: world.root.join("store"),
        kb: world.tree.clone(),
        cwd: world.tree.clone(),
        clock: Some(1_800_000_000),
        timeout: 5,
        stops: Default::default(),
    };
    let fetch = format!("fetch beyond {here}");
    let filed = ["kb tree", fetch.as_str()];
    let only = [fetch.as_str()];
    let row = Row {
        tool: &tool,
        call: call("web", Kind::Web, &format!("{here}/a"), ""),
        judge: Judge::default(),
        claims: if write { &filed } else { &only },
        // The page and its commit in the store, and the KB's index, which
        // citing builds; else the private copy.
        also: if write {
            &["clone", "tree/.git/writfold"]
        } else {
            &["store"]
        },
        reaches: &["here"],
        changes: if write { &["clone"] } else { &["store"] },
    };
    let how: (&[Act], &str) = match write {
        true => (&[], "-- pin"),
        false => (&[Act::Write], "not filed in the attached store scratch"),
    };
    check_as(&world, &session.places(&world, &home), row, how)
}

fn a_page_filed_in_a_store() -> TestResult {
    page_and_store(true)
}

fn a_childs_page_not_filed() -> TestResult {
    page_and_store(false)
}

fn a_file_read() -> TestResult {
    let world = World::new("read")?;
    let (session, home) = (session(), world.root.join("home"));
    let tool = crate::tools::Read {
        tree: world.tree.clone(),
        trees: Default::default(),
        work: Default::default(),
        retained: Default::default(),
        seen: Default::default(),
        pins: Default::default(),
    };
    let row = Row {
        tool: &tool,
        call: call("read", Kind::Read, "README.md", ""),
        judge: Judge::default(),
        claims: &["read tree $R/tree/README.md"],
        also: &[],
        reaches: &[],
        changes: &[],
    };
    check(&world, &session.places(&world, &home), row)
}

/// A skill that names a plan, loaded by a child: the text, and no splice.
fn a_childs_skill() -> TestResult {
    let world = World::new("skill")?;
    put(
        &world.tree.join(".writfold/skills/review.toml"),
        "schema = \"writfold-skill/1\"\nid = \"review\"\nplan = \"rev\"\ninstructions = \"Read the diff.\\n\"\n",
    )?;
    put(
        &world.tree.join(".writfold/plans/rev.toml"),
        "schema = \"writfold-plan/1\"\nname = \"rev\"\nsteps = [\"look:\"]\n",
    )?;
    let (session, home) = (session(), world.root.join("home"));
    let tool = crate::tools::Skill::of(&world.tree, &world.tree, "s1", &Default::default());
    let row = Row {
        tool: &tool,
        call: call("skill", Kind::Skill, "review", ""),
        judge: Judge::default(),
        claims: &["skill tree"],
        also: &[],
        reaches: &[],
        changes: &[],
    };
    let how: (&[Act], &str) = (&[Act::Plan], "not spliced");
    check_as(&world, &session.places(&world, &home), row, how)
}

fn a_child_adopted() -> TestResult {
    let world = World::new("adopt")?;
    let (session, home) = (session(), world.root.join("home"));
    let child = AgentId(1);
    let trees = crate::trees::Trees::new(&world.tree, &world.tree.join(".git"), "s1");
    trees.grow(child, 1);
    put(
        &trees.root(child, &world.tree)?.join("child.txt"),
        "child\n",
    )?;
    trees.seal(child);
    let tool = crate::tools::Adopt {
        tree: world.tree.clone(),
        trees,
        seen: Default::default(),
    };
    let row = Row {
        tool: &tool,
        call: call("adopt", Kind::Write, "agent:1", "1"),
        judge: Judge::default(),
        claims: &["write tree"],
        // Git's own record of having applied it.
        also: &["tree/.git"],
        reaches: &[],
        changes: &["tree/child.txt"],
    };
    check(&world, &session.places(&world, &home), row)
}

fn kb_verb(kb: &Path, words: &[&str]) -> String {
    let args: Vec<String> = words.iter().map(|word| (*word).to_owned()).collect();
    let out = writfold_app::kb::main(&args, kb.to_path_buf());
    out.stdout + &out.stderr
}

fn a_plan_recorded() -> TestResult {
    let world = World::new("kb")?;
    let (session, home) = (session(), world.root.join("home"));
    let tool = crate::tools::Kb {
        kb: world.tree.clone(),
        cwd: world.tree.clone(),
        session: "s1".into(),
        trees: Default::default(),
        roots: Default::default(),
        stops: Default::default(),
    };
    let line = "checkpoint --new-run --project demo --task t --note start";
    let row = Row {
        tool: &tool,
        call: call("kb", Kind::Kb, line, ""),
        judge: Judge::default(),
        claims: &["plan tree"],
        // The run's records, which the KB keeps.
        also: &["tree/.git", "tree/.writfold", "tree/runs"],
        reaches: &[],
        changes: &["tree"],
    };
    check(&world, &session.places(&world, &home), row)
}

/// A KB with a delivery mode, a route that writes what it is sent, a run and
/// one candidate.
fn candidate(world: &World) -> TestResult<(Delivering, String)> {
    put(
        &world.tree.join(".writfold/deliveries/slack-summary.toml"),
        "schema = \"writfold-delivery-mode/1\"\nmode = \"slack-summary\"\nchecks = [\"paragraphs.bounded\"]\nparagraph_words = 40\n",
    )?;
    put(
        &world.tree.join(".writfold/deliveries/guard.toml"),
        "schema = \"writfold-guard/1\"\nroutes = [\"sh post.sh: mode=slack-summary body=--text\"]\n",
    )?;
    let post = format!(
        "#!/bin/sh\necho route >> '{}'\nprintf '%s' \"$2\" > sent.txt\n",
        world.root.join("log").display()
    );
    program(&world.tree.join("post.sh"), &post)?;
    put(&world.tree.join("draft.md"), "Shipped the fix.\n")?;
    let checkpoint = [
        "checkpoint",
        "--new-run",
        "--project",
        "demo",
        "--task",
        "post",
        "--note",
        "start",
    ];
    let out = kb_verb(&world.tree, &checkpoint);
    let run = (out
        .split_whitespace()
        .nth(1)
        .filter(|id| id.starts_with("run-")))
    .ok_or(format!("no run: {out}"))?
    .to_owned();
    let prepare = [
        "deliver",
        "prepare",
        "--mode",
        "slack-summary",
        "--from",
        "draft.md",
        "--audience",
        "internal",
        "--destination",
        "#team",
        "--run",
        &run,
    ];
    let said = kb_verb(&world.tree, &prepare);
    let id = (said.split_whitespace())
        .find(|word| word.starts_with("2026") || word.len() == 13 && word.contains('Z'))
        .ok_or(format!("no candidate: {said}"))?
        .trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-')
        .to_owned();
    let delivering = Delivering {
        kb: world.tree.clone(),
        cwd: world.tree.clone(),
        session: "s1".into(),
        clock: None,
        servers: Vec::new(),
        limits: Default::default(),
    };
    Ok((delivering, id))
}

fn a_candidate_checked() -> TestResult {
    let world = World::new("deliver")?;
    let (session, home) = (session(), world.root.join("home"));
    let (delivering, id) = candidate(&world)?;
    let tool = Deliver(delivering);
    let row = Row {
        tool: &tool,
        call: call("deliver", Kind::Deliver, &id, ""),
        judge: Judge::default(),
        claims: &["deliver tree"],
        // The record of the check, and the KB's index it reads by.
        also: &["tree/runs", "tree/.git/writfold"],
        reaches: &[],
        changes: &[],
    };
    check(&world, &session.places(&world, &home), row)
}

fn a_candidate_published() -> TestResult {
    let world = World::new("publish")?;
    let (session, home) = (session(), world.root.join("home"));
    let (delivering, id) = candidate(&world)?;
    // A candidate is posted once its check has passed.
    let check_it = call("deliver", Kind::Deliver, &id, "");
    let checked = crate::tools::done(&Deliver(delivering.clone()), &check_it);
    assert_eq!(checked.status, Status::Ok, "{}", checked.text);
    let tool = Publish(delivering);
    let row = Row {
        tool: &tool,
        call: call("publish", Kind::Publish, &id, "sh post.sh"),
        judge: Judge::default(),
        claims: &["publish tree"],
        // What the route's program wrote, and the record of the post.
        also: &["tree/sent.txt", "tree/runs", "tree/.writfold", "tree/.git"],
        reaches: &["route"],
        changes: &["tree/sent.txt"],
    };
    check(&world, &session.places(&world, &home), row)
}

/// What sets one row up and checks it.
type Scene = fn() -> TestResult;

/// One row for each tool that acts, and a second where it acts two ways.
const ROWS: [(&str, Scene); 17] = [
    ("skill", a_childs_skill),
    ("worktree", a_worktree_added),
    ("run", a_command_run),
    ("web", a_page_fetched_through_a_redirect),
    ("web", a_page_filed_in_a_store),
    ("web", a_childs_page_not_filed),
    ("kb", a_gate_run),
    ("read", a_file_read),
    ("edit", created_in_the_tree),
    ("edit", written_beyond_the_trees),
    ("commit", committed),
    ("run", a_long_result_kept),
    ("report", a_report_drafted),
    ("adopt", a_child_adopted),
    ("kb", a_plan_recorded),
    ("deliver", a_candidate_checked),
    ("publish", a_candidate_published),
];

/// The tools of the registry with no row: they change nothing and reach
/// nothing. `search` is in the authority table, which fails on a
/// claim that was not held.
const ONLY_READ: [&str; 1] = ["search"];

#[test]
fn what_each_tool_does_is_what_it_claimed() -> TestResult {
    let registry = include_str!("../../tools.rs");
    let tools: Vec<&str> = (registry.lines())
        .filter_map(|line| {
            let (name, rest) = line.trim().strip_prefix('"')?.split_once('"')?;
            rest.starts_with(" => Some(&self.").then_some(name)
        })
        .collect();
    assert!(tools.len() >= 12, "the registry was not read: {tools:?}");
    for tool in tools {
        let has = ROWS.iter().any(|(name, _)| *name == tool);
        assert!(
            has || ONLY_READ.contains(&tool),
            "the tool `{tool}` has no row"
        );
    }
    for (tool, row) in ROWS {
        row().map_err(|why| format!("{tool}: {why}"))?;
    }
    Ok(())
}
