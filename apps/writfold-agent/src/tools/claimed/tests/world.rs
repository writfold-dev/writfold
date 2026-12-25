//! The world a row runs in, and how what was done is compared with what
//! was claimed.
pub(super) use crate::tools::{
    Commit, Deliver, Delivering, Edit, Publish, Report, Retained, Run, Web, Worktree,
    effects::Paths,
};
pub(super) use std::collections::BTreeMap;
pub(super) use std::ffi::OsString;
pub(super) use std::io::{Read as _, Write as _};
pub(super) use std::net::TcpListener;
pub(super) use std::os::unix::fs::PermissionsExt as _;
pub(super) use std::path::{Path, PathBuf};
pub(super) use std::sync::{Arc, Mutex};
pub(super) use writfold_harness::claim::{Claims, Judge};
pub(super) use writfold_harness::id::{AgentId, CallId};
pub(super) use writfold_harness::tool::{Allowed, Call, Kind, Status, Tool};
pub(super) use writfold_harness::wants::{Act, At, Places, Want};
pub(super) use writfold_runtime::testdir::{Dir, command};

pub(super) type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// `tree` is the work tree and the KB; `beyond` is outside it; `bin` holds
/// the fake programs, which log to `log`.
pub(super) struct World {
    pub(super) _dir: Dir,
    pub(super) root: PathBuf,
    pub(super) tree: PathBuf,
    pub(super) asked: Arc<Mutex<Vec<String>>>,
}

pub(super) fn put(path: &Path, text: &str) -> TestResult {
    std::fs::create_dir_all(path.parent().ok_or("no folder")?)?;
    std::fs::write(path, text)?;
    Ok(())
}

pub(super) fn program(path: &Path, script: &str) -> TestResult {
    put(path, script)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))?;
    Ok(())
}

/// Every file under `at`, with its bytes.
pub(super) fn walk(at: &Path, found: &mut BTreeMap<PathBuf, Vec<u8>>) {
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
    pub(super) fn new(name: &str) -> TestResult<Self> {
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

    pub(super) fn git(&self, args: &[&str]) -> TestResult {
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

    pub(super) fn env(&self) -> Vec<(OsString, OsString)> {
        let mut path = self.root.join("bin").into_os_string();
        path.push(":");
        path.push(std::env::var_os("PATH").unwrap_or_default());
        vec![
            ("PATH".into(), path),
            ("HOME".into(), self.root.join("home").into()),
            ("GIT_CONFIG_NOSYSTEM".into(), "1".into()),
        ]
    }

    pub(super) fn files(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut found = BTreeMap::new();
        walk(&self.root, &mut found);
        found.remove(&self.root.join("log"));
        found
    }

    /// A server on this machine that answers every request with `reply` and
    /// records that `name` was asked.
    pub(super) fn server(&self, name: &'static str, reply: String) -> TestResult<String> {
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
pub(super) struct Row<'a> {
    pub(super) tool: &'a dyn Tool,
    pub(super) call: Call,
    /// Said of the call for a claim it does not hold: a redirect's.
    pub(super) judge: Judge,
    /// The claims, as `act place target`, `$R` being the world's folder.
    pub(super) claims: &'a [&'a str],
    /// What a claim writes besides its own target, each a path of the world.
    pub(super) also: &'a [&'a str],
    /// The programs and servers its claims cover.
    pub(super) reaches: &'a [&'a str],
    /// Files that must be seen changed, so no row passes by doing nothing.
    pub(super) changes: &'a [&'a str],
}

pub(super) fn call(tool: &str, kind: Kind, subject: &str, args: &str) -> Call {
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
pub(super) fn written(world: &World, want: &Want) -> String {
    let root = world.root.display().to_string();
    let name = (want.name.join("/"))
        .replace(&root, "$R")
        .replace(root.trim_start_matches('/'), "$R");
    let act = format!("{:?} {:?}", want.act, want.at).to_lowercase();
    format!("{act} {name}").trim_end().to_owned()
}

/// Whether a write the tool claimed names `file`.
pub(super) fn targeted(world: &World, want: &Want, file: &Path) -> bool {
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

pub(super) fn check(world: &World, places: &dyn Places, row: Row<'_>) -> TestResult {
    check_as(world, places, row, (&[], ""))
}

/// [`check`] for a child, which lacks the acts of `without`: what it is
/// told holds `says`.
pub(super) fn check_as(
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
    // A redirect to a server of this machine is followed in open alone.
    allowed.open = matches!(row.call.kind, Kind::Shell | Kind::Web);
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
pub(super) struct Session {
    pub(super) work: crate::work::Folders,
    pub(super) trees: crate::trees::Trees,
    pub(super) roots: crate::roots::Shared,
}

impl Session {
    pub(super) fn places<'a>(&'a self, world: &'a World, home: &'a Path) -> Paths<'a> {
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

pub(super) fn session() -> Session {
    Session {
        work: Default::default(),
        trees: Default::default(),
        roots: Default::default(),
    }
}

pub(super) fn edit(world: &World) -> Edit {
    Edit {
        tree: world.tree.clone(),
        trees: Default::default(),
        work: Default::default(),
        kb: world.tree.clone(),
        seen: Default::default(),
    }
}
