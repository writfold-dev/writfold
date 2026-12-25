//! Rows that reach a server or an attached store.
use super::records::kb_verb;
use super::world::*;
use writfold_core::native::approval::Mode;

/// A redirect to a second server, in open: each origin is claimed before it
/// is asked.
pub(super) fn a_page_fetched_through_a_redirect() -> TestResult {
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
        resolve: crate::tools::web::address::system(),
    };
    let claims = [
        format!("fetch guarded {here}"),
        format!("fetch guarded {there}"),
    ];
    let claims: Vec<&str> = claims.iter().map(String::as_str).collect();
    let row = Row {
        tool: &tool,
        call: call("web", Kind::Web, &format!("{here}/a"), ""),
        // What open says: a server of this machine is followed there alone.
        judge: Judge::of(writfold_core::native::authority::mode(Mode::Open), true),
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
pub(super) fn a_worktree_is_claimed_where_the_classifier_places_it() -> TestResult {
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

pub(super) fn a_gate_run() -> TestResult {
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
pub(super) fn attach(world: &World) -> TestResult {
    let upstream = world.root.join("origin");
    put(&upstream.join("README.md"), "# Scratch\n")?;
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
    at(&upstream, &["init", "-q", "-b", "main"])?;
    at(&upstream, &["add", "-A"])?;
    at(&upstream, &["commit", "-q", "-m", "start"])?;
    let clone = world.root.join("clone").display().to_string();
    let url = format!("file://{}", upstream.display());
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
pub(super) fn page_and_store(without: &'static [Act]) -> TestResult {
    let write = without.is_empty();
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
        resolve: crate::tools::web::address::system(),
    };
    let fetch = format!("fetch guarded {here}");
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
    let how: (&[Act], &str) = match without {
        [] => (&[], "-- pin"),
        [Act::Write] => (without, "scratch: this agent has no right to write"),
        _ => (without, "scratch: the record was not allowed"),
    };
    check_as(&world, &session.places(&world, &home), row, how)
}

pub(super) fn a_page_filed_in_a_store() -> TestResult {
    page_and_store(&[])
}

pub(super) fn a_childs_page_not_filed() -> TestResult {
    page_and_store(&[Act::Write])
}

/// A record a `no` took: the page is fetched and not filed.
pub(super) fn a_page_whose_record_was_not_allowed() -> TestResult {
    page_and_store(&[Act::Kb])
}
