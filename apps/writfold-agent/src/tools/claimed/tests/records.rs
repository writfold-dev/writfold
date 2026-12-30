//! Rows for reading and for the KB's records.
use super::world::*;

pub(super) fn a_file_read() -> TestResult {
    let world = World::new("read")?;
    let (session, home) = (session(), world.root.join("home"));
    let tool = crate::tools::Read {
        pictures: Default::default(),
        tree: world.tree.clone(),
        kb: world.tree.clone(),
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
pub(super) fn a_childs_skill() -> TestResult {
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

pub(super) fn a_child_adopted() -> TestResult {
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

pub(super) fn kb_verb(kb: &Path, words: &[&str]) -> String {
    let args: Vec<String> = words.iter().map(|word| (*word).to_owned()).collect();
    let out = writfold_app::kb::main(&args, kb.to_path_buf());
    out.stdout + &out.stderr
}

pub(super) fn a_plan_recorded() -> TestResult {
    let world = World::new("kb")?;
    let (session, home) = (session(), world.root.join("home"));
    let tool = crate::tools::Kb {
        kb: world.tree.clone(),
        cwd: world.tree.clone(),
        session: "s1".into(),
        trees: Default::default(),
        roots: Default::default(),
        stops: Default::default(),
        names: Default::default(),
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
pub(super) fn candidate(world: &World) -> TestResult<(Delivering, String)> {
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

pub(super) fn a_candidate_checked() -> TestResult {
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

pub(super) fn a_candidate_published() -> TestResult {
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
