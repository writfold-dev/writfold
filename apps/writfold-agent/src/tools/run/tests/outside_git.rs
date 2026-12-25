//! What a command outside the sandbox makes is the operator's: the host
//! runs Git there, and not in what a contained command made.
use super::*;
use writfold_harness::event::{WorkAsk, WorkBy, WorkPlace};
use writfold_harness::tool::Allowed;
use writfold_runtime::git::host;

/// A tool in a tree with no repository, as a session that began there.
fn plain(name: &str) -> Result<Guarded<Run>, String> {
    let run = tool(name)?;
    std::fs::remove_dir_all(run.tree.join(".git")).map_err(|e| e.to_string())?;
    host::open(None, &[&run.tree], false).map_err(|e| e.to_string())?;
    Ok(run)
}

fn outside(run: &Guarded<Run>, line: &str) -> Status {
    let asked = call(
        line,
        serde_json::json!({"outside": true, "why": "the operator's"}),
    );
    run.approve(&asked);
    run.run_given(&asked, &mut |_| {}).status
}

#[test]
fn a_repository_an_approved_outside_run_makes_is_used() -> TestResult {
    let run = plain("adopts")?;
    assert_eq!(outside(&run, "git init -q"), Status::Ok);
    assert_eq!(host::refused(&run.tree), None);
    assert!(
        writfold_runtime::git::start::operator(
            &run.tree,
            writfold_runtime::git::start::Does::Reads,
            "rev-parse"
        )
        .is_ok()
    );
    Ok(())
}

#[test]
fn a_contained_repository_stays_untrusted_after_an_outside_run() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let run = plain("stays")?;
    let made = call("git init -q", serde_json::json!({"write": true}));
    // The result calls it a write to a reserved place; the repository is
    // there all the same.
    run.run_given(&made, &mut |_| {});
    assert!(run.tree.join(".git/HEAD").is_file());
    assert!(host::refused(&run.tree).is_some());
    assert_eq!(outside(&run, "git init -q; git status"), Status::Ok);
    let why = host::refused(&run.tree).ok_or("trusted")?;
    assert!(why.contains("a contained command of this session"), "{why}");
    // Removed and made anew by the operator's command, it is theirs.
    assert_eq!(outside(&run, "rm -rf .git; git init -q"), Status::Ok);
    assert_eq!(host::refused(&run.tree), None);
    Ok(())
}

/// Commit with the host's `commit`, as the operator whose home is `home`.
fn commit(run: &Guarded<Run>, home: &Dir) -> Result<String, String> {
    std::fs::write(
        home.join(".gitconfig"),
        "[user]\nname = Op\nemail = op@example.invalid\n",
    )
    .map_err(|e| e.to_string())?;
    std::fs::write(run.tree.join("f"), "x\n").map_err(|e| e.to_string())?;
    let env = vec![
        ("PATH".into(), std::env::var_os("PATH").unwrap_or_default()),
        ("HOME".into(), home.to_path_buf().into()),
    ];
    let tool =
        crate::tools::Commit::with_env(run.tree.clone(), run.tree.clone(), Default::default(), env);
    let args = r#"{"message":"one","paths":["f"],"branch":"topic"}"#;
    let call = Call {
        net: false,
        shows: Vec::new(),
        commit: tool.planned(AgentId::MAIN, args).map(Box::new),
        id: CallId(9),
        agent: AgentId::MAIN,
        tool: "commit".into(),
        kind: Kind::Commit,
        subject: "one".into(),
        args: args.into(),
    };
    let done = tool.run(&call, &Allowed::none(), &mut |_| {});
    match done.status {
        Status::Ok => Ok(done.text),
        _ => Err(done.text),
    }
}

/// A repository with one commit, made by the command.
const MADE: &str =
    "git init -q -b main && git -c user.name=t -c user.email=t@t commit -q --allow-empty -m first";

#[test]
fn open_git_init_then_commit_needs_no_new_start() -> TestResult {
    let run = plain("open-commit")?;
    let home = Dir::new("run-open-home").map_err(|e| e.to_string())?;
    let made = call(MADE, serde_json::json!({}));
    let out = run.run_open(&made, &mut |_| {});
    assert_eq!(out.status, Status::Ok, "{}", out.text);
    commit(&run, &home)?;
    Ok(())
}

#[test]
fn an_approved_outside_git_init_then_commit_needs_no_new_start() -> TestResult {
    let run = plain("yes-commit")?;
    let home = Dir::new("run-yes-home").map_err(|e| e.to_string())?;
    assert_eq!(outside(&run, MADE), Status::Ok);
    commit(&run, &home)?;
    Ok(())
}

#[test]
fn a_contained_repository_is_not_committed_to_until_work_names_it() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let run = plain("work-names")?;
    let home = Dir::new("run-work-home").map_err(|e| e.to_string())?;
    let made = call(MADE, serde_json::json!({"write": true}));
    run.run_given(&made, &mut |_| {});
    let why = commit(&run, &home).err().ok_or("committed")?;
    assert!(why.contains("type /work"), "{why}");
    // `/work` on the tree adds no folder; it is the operator's yes.
    let ask = WorkAsk::Add {
        path: run.tree.display().to_string(),
        place: WorkPlace {
            holds_home: false,
            holds_tree: true,
            sign_in: false,
            tool_root: false,
            reserved: false,
            unlooked: false,
        },
        by: WorkBy::Typed,
    };
    let (said, done) = crate::work::used(&ask, &run.tree);
    assert!(said.is_some() && done, "{said:?}");
    commit(&run, &home)?;
    Ok(())
}
