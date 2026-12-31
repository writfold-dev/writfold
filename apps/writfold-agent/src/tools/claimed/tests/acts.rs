//! Rows for the tools that write, run and report.
use super::world::*;

/// `create` and `edit`, in the tree and beyond it.
pub(super) fn created_in_the_tree() -> TestResult {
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

pub(super) fn written_beyond_the_trees() -> TestResult {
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

pub(super) fn committed() -> TestResult {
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

pub(super) fn pushed() -> TestResult {
    let world = World::new("push")?;
    let (session, home) = (session(), world.root.join("home"));
    let bare = world.root.join("remote.git");
    std::fs::create_dir_all(&bare)?;
    command("git")
        .arg("-C")
        .arg(&bare)
        .args(["init", "--bare", "-q"])
        .status()?;
    world.git(&["remote", "add", "up", &bare.display().to_string()])?;
    let tool = Push {
        tree: world.tree.clone(),
        trees: Default::default(),
        work: Default::default(),
        env: world.env(),
        bound: std::time::Duration::from_secs(30),
    };
    let args = r#"{"branch":"main","remote":"up"}"#;
    let mut asked = call("push", Kind::Push, "up/main", args);
    asked.commit = tool.planned(AgentId::MAIN, args).map(Box::new);
    let row = Row {
        tool: &tool,
        call: asked,
        judge: Judge::default(),
        claims: &["push beyond up/main"],
        also: &["remote.git", "tree/.git"],
        reaches: &["git"],
        changes: &["remote.git/refs/heads/main"],
    };
    check(&world, &session.places(&world, &home), row)
}

pub(super) fn forwarded() -> TestResult {
    let world = World::new("forward")?;
    let (session, home) = (session(), world.root.join("home"));
    world.git(&["checkout", "-q", "-b", "ahead"])?;
    put(&world.tree.join("extra.txt"), "new\n")?;
    world.git(&["add", "extra.txt"])?;
    world.git(&["commit", "-q", "-m", "ahead"])?;
    world.git(&["checkout", "-q", "main"])?;
    let tool = Forward {
        tree: world.tree.clone(),
        trees: Default::default(),
        work: Default::default(),
        env: world.env(),
        bound: std::time::Duration::from_secs(30),
    };
    let args = r#"{"to":"ahead"}"#;
    let mut asked = call("forward", Kind::Forward, "ahead", args);
    asked.commit = tool.planned(AgentId::MAIN, args).map(Box::new);
    let row = Row {
        tool: &tool,
        call: asked,
        judge: Judge::default(),
        claims: &["commit tree main"],
        also: &["tree/.git", "tree/extra.txt"],
        reaches: &["git"],
        changes: &["tree/.git/refs/heads/main", "tree/extra.txt"],
    };
    check(&world, &session.places(&world, &home), row)
}

pub(super) fn merged() -> TestResult {
    let world = World::new("merge")?;
    let (session, home) = (session(), world.root.join("home"));
    world.git(&["checkout", "-q", "-b", "ahead"])?;
    put(&world.tree.join("extra.txt"), "new\n")?;
    world.git(&["add", "extra.txt"])?;
    world.git(&["commit", "-q", "-m", "ahead"])?;
    world.git(&["checkout", "-q", "main"])?;
    let tool = Merge {
        tree: world.tree.clone(),
        trees: Default::default(),
        work: Default::default(),
        seen: Default::default(),
        env: world.env(),
        bound: std::time::Duration::from_secs(30),
        proposals: Default::default(),
        undo: Default::default(),
        before_change_file: None,
    };
    let args = r#"{"how":"forward","from":"ahead"}"#;
    let mut asked = call("merge", Kind::Forward, "ahead", args);
    asked.commit = tool.planned(AgentId::MAIN, args).map(Box::new);
    let row = Row {
        tool: &tool,
        call: asked,
        judge: Judge::default(),
        claims: &["commit tree main"],
        also: &["tree/.git", "tree/extra.txt"],
        reaches: &["git"],
        changes: &["tree/.git/refs/heads/main", "tree/extra.txt"],
    };
    check(&world, &session.places(&world, &home), row)
}

pub(super) fn a_worktree_added() -> TestResult {
    let world = World::new("worktree")?;
    let (session, home) = (session(), world.root.join("home"));
    let tool = Worktree {
        tree: world.tree.clone(),
        kb: world.tree.clone(),
        trees: Default::default(),
        work: Default::default(),
        shown: Default::default(),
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
pub(super) fn command_row(name: &str, line: &str, also: &[&str], changes: &[&str]) -> TestResult {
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
            ..Retained::default()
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

pub(super) fn a_command_run() -> TestResult {
    command_row(
        "run",
        "PATH=$R/bin:$PATH probe one > $R/beyond/out.txt",
        &["tree", "beyond"],
        &["beyond/out.txt"],
    )
}

/// What a tool cut is kept beside the session, as Writfold's own record:
/// no claim names it.
pub(super) fn a_long_result_kept() -> TestResult {
    command_row(
        "retain",
        "PATH=$R/bin:$PATH probe one; seq 1 100000",
        &["results", "tree/.git"],
        &["results/a0-1"],
    )
}

pub(super) fn a_report_drafted() -> TestResult {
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
