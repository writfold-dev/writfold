//! End-to-end scripted acceptance tests for #858 (`push` asks again after the
//! branch moves) and #1313 (shown read-only repo -> `worktree` -> `edit` ->
//! `forward` -> `commit`: 2 boxes in `auto`, 1 in `flow`, 0 `outside`).
use super::super::{Where, flagged, tool_set};
use crate::core_policy::CorePolicy;
use std::path::{Path, PathBuf};
use writfold_core::native::approval::Mode;
use writfold_harness::{
    detail::Detail,
    drive::{Driver, Ports},
    engine::Engine,
    event::{Answer, Event, View},
    id::AgentId,
    mock::ScriptedModel,
    port::ModelStep,
    standings::{Standings, Words},
    tool::Kind,
};
use writfold_runtime::testdir::{Dir, command};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn put(path: &Path, text: &str) -> TestResult {
    std::fs::create_dir_all(path.parent().ok_or("no parent")?)?;
    std::fs::write(path, text)?;
    Ok(())
}

fn git(dir: &Path, args: &[&str]) -> TestResult<String> {
    let done = command("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.email=t@example.invalid", "-c", "user.name=t"])
        .args(args)
        .output()?;
    if !done.status.success() {
        let err = String::from_utf8_lossy(&done.stderr);
        return Err(format!("git {args:?} failed: {err}").into());
    }
    Ok(String::from_utf8_lossy(&done.stdout).trim_end().to_owned())
}

fn init_repo(at: &Path, file: &str, body: &str) -> TestResult {
    put(&at.join(file), body)?;
    git(at, &["init", "-q", "-b", "main"])?;
    git(at, &["add", file])?;
    git(at, &["commit", "-q", "-m", "fixture"])?;
    Ok(())
}

fn env_for(home: &Path) -> Vec<(std::ffi::OsString, std::ffi::OsString)> {
    vec![
        ("PATH".into(), std::env::var_os("PATH").unwrap_or_default()),
        ("HOME".into(), home.to_path_buf().into()),
        ("GIT_CONFIG_NOSYSTEM".into(), "1".into()),
    ]
}

fn call_step(tool: &str, kind: Kind, subject: &str, args: serde_json::Value) -> ModelStep {
    ModelStep::Call {
        tool: tool.into(),
        kind,
        subject: subject.into(),
        args: args.to_string(),
    }
}

fn run_turn(
    driver: &mut Driver,
    engine: &mut Engine,
    (model, policy, set): (
        &mut ScriptedModel,
        &mut CorePolicy,
        &crate::tools::CoreTools,
    ),
    (prompt, steps): (&str, Vec<Vec<ModelStep>>),
    answer_with: impl Fn(&Detail) -> Answer,
) -> Vec<Detail> {
    model.script(AgentId::MAIN, steps);
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: prompt.into(),
        blocks: Vec::new(),
    });
    let mut ports = Ports {
        model,
        policy,
        tools: set,
        journal: None,
    };
    let mut asked = Vec::new();
    for _ in 0..30 {
        let views = driver.settle(engine, &mut ports, 200);
        let boxes: Vec<_> = views
            .into_iter()
            .filter_map(|v| match v {
                View::Asked {
                    request, detail, ..
                } => Some((request, *detail)),
                _ => None,
            })
            .collect();
        if boxes.is_empty() {
            break;
        }
        for (request, detail) in boxes {
            let answer = answer_with(&detail);
            let digest = detail.digest.clone();
            asked.push(detail);
            driver.push(Event::OperatorAnswer {
                request,
                answer,
                words: 0,
                said: None,
                folders: false,
                digest,
            });
        }
    }
    asked
}

struct ShownWorld {
    _dir: Dir,
    repo_b: PathBuf,
    wt_b: PathBuf,
    home: PathBuf,
    at: Where,
}

fn make_shown_world(mode: Mode) -> TestResult<ShownWorld> {
    let dir = Dir::new(&format!("flow-1313-{mode:?}"))?;
    let top = std::fs::canonicalize(&dir)?;
    let (tree_a, repo_b, wt_b, home) = (
        top.join("a"),
        top.join("b"),
        top.join("b-topic"),
        top.join("home"),
    );
    init_repo(&tree_a, "x", "tree-a\n")?;
    std::fs::create_dir_all(tree_a.join("inventory/assets"))?;
    init_repo(&repo_b, "base.txt", "v1\n")?;
    put(&repo_b.join("work.txt"), "old\n")?;
    git(&repo_b, &["add", "work.txt"])?;
    git(&repo_b, &["commit", "-q", "-m", "add work.txt"])?;
    put(
        &home.join(".gitconfig"),
        "[user]\nname = Op\nemail = op@example.invalid\n",
    )?;
    let op_dir = home.join(".config/writfold");
    put(
        &op_dir.join("harness.toml"),
        &format!(
            "schema = \"writfold-harness/1\"\n[[hold]]\nin = \"{}\"\nscopes = [\"read:{}\"]\n",
            tree_a.display(),
            repo_b.display(),
        ),
    )?;
    let loaded = std::sync::Arc::new(crate::standings::Settings::load(
        Some(&op_dir),
        None,
        &tree_a,
        &tree_a,
        Some(&home),
    )?);
    let at = Where {
        kb: tree_a.clone(),
        run: "r1".into(),
        cwd: tree_a,
        session: format!("s-1313-{mode:?}"),
        clock: None,
        instructions: false,
        work: Vec::new(),
        no_kept: false,
        mode: Some(mode),
        settings: Some(loaded),
    };
    Ok(ShownWorld {
        _dir: dir,
        repo_b,
        wt_b,
        home,
        at,
    })
}

fn turn1_steps(repo_b: &Path, wt_path: &str, work_file: &str) -> Vec<Vec<ModelStep>> {
    vec![
        vec![call_step(
            "worktree",
            Kind::Worktree,
            wt_path,
            serde_json::json!({
                "repository": repo_b.display().to_string(),
                "branch": "topic",
                "path": wt_path,
            }),
        )],
        vec![call_step(
            "read",
            Kind::Read,
            work_file,
            serde_json::json!({"path": work_file}),
        )],
        vec![call_step(
            "edit",
            Kind::Write,
            work_file,
            serde_json::json!({"before": "old\n", "after": "edited\n"}),
        )],
        vec![ModelStep::Text("Edited.".into()), ModelStep::Done],
    ]
}

fn turn2_steps(wt_path: &str, work_file: &str) -> Vec<Vec<ModelStep>> {
    vec![
        vec![call_step(
            "forward",
            Kind::Forward,
            "main",
            serde_json::json!({"to": "main", "repository": wt_path}),
        )],
        vec![call_step(
            "commit",
            Kind::Commit,
            "Update work.txt",
            serde_json::json!({"message": "Update work.txt", "paths": [work_file]}),
        )],
        vec![ModelStep::Text("Done.".into()), ModelStep::Done],
    ]
}

fn run_shown_flow(mode: Mode, expected_boxes: usize) -> TestResult {
    let world = make_shown_world(mode)?;
    let mut policy = CorePolicy::open(&world.at.kb, &world.at.cwd, &world.at.session, None)?;
    policy.run = Some(world.at.run.clone());
    let mut set = tool_set(&world.at, &mut policy);
    let env = env_for(&world.home);
    (set.worktree.env, set.forward.env, set.commit.env) = (env.clone(), env.clone(), env);

    let standings = (world.at.settings.as_ref())
        .map(|s| s.standings.clone())
        .unwrap_or_default();
    let mut engine = Engine::new().0.with_standings(standings);
    let mut driver = Driver::default();
    driver.push(Event::SessionStart);
    driver.push(Event::Mode(mode));
    flagged(&mut driver, &world.at, &set, false)?;

    let mut model = ScriptedModel::default();
    let wt_path = world.wt_b.display().to_string();
    let work_file = world.wt_b.join("work.txt").display().to_string();
    let t1 = turn1_steps(&world.repo_b, &wt_path, &work_file);
    let boxes1 = run_turn(
        &mut driver,
        &mut engine,
        (&mut model, &mut policy, &set),
        ("T1", t1),
        |_| Answer::Once,
    );
    assert!(world.wt_b.is_dir());
    assert_eq!(engine.work_folders(), vec![wt_path.clone()]);

    put(&world.repo_b.join("base.txt"), "v2\n")?;
    git(&world.repo_b, &["commit", "-qam", "advance main"])?;
    let new_main = git(&world.repo_b, &["rev-parse", "main"])?;

    let t2 = turn2_steps(&wt_path, &work_file);
    let boxes2 = run_turn(
        &mut driver,
        &mut engine,
        (&mut model, &mut policy, &set),
        ("T2", t2),
        |detail| match detail.commit.as_ref().and_then(|c| c.branch.as_ref()) {
            Some(_) => Answer::Session,
            None => Answer::Once,
        },
    );
    verify_shown_flow(&world, mode, expected_boxes, &new_main, boxes1, boxes2)
}

fn verify_shown_flow(
    world: &ShownWorld,
    mode: Mode,
    expected_boxes: usize,
    new_main: &str,
    boxes1: Vec<Detail>,
    boxes2: Vec<Detail>,
) -> TestResult {
    let total: Vec<_> = boxes1.into_iter().chain(boxes2).collect();
    assert_eq!(
        total.len(),
        expected_boxes,
        "mode={mode:?}: boxes={:?}",
        total.iter().map(|d| (&d.does, &d.rung)).collect::<Vec<_>>()
    );
    assert!(total.iter().all(|d| d.rung != "no sandbox"));
    assert_eq!(git(&world.wt_b, &["rev-parse", "HEAD~1"])?, new_main);
    assert_eq!(
        git(&world.wt_b, &["log", "-1", "--format=%s"])?,
        "Update work.txt"
    );
    assert_eq!(
        std::fs::read_to_string(world.wt_b.join("base.txt"))?,
        "v2\n"
    );
    assert_eq!(
        std::fs::read_to_string(world.wt_b.join("work.txt"))?,
        "edited\n"
    );
    assert_eq!(
        std::fs::read_to_string(world.repo_b.join("work.txt"))?,
        "old\n"
    );
    Ok(())
}

#[test]
fn shown_repo_worktree_edit_forward_commit_counts_questions_in_auto_and_flow() -> TestResult {
    run_shown_flow(Mode::Auto, 2)?;
    run_shown_flow(Mode::Flow, 1)
}

fn push_steps() -> Vec<Vec<ModelStep>> {
    vec![
        vec![call_step(
            "push",
            Kind::Push,
            "origin/main",
            serde_json::json!({"branch": "main", "remote": "origin"}),
        )],
        vec![ModelStep::Text("Pushed.".into()), ModelStep::Done],
    ]
}

#[test]
fn push_twice_after_branch_moves_asks_again_against_bare_remote() -> TestResult {
    let dir = Dir::new("push-twice-bare")?;
    let top = std::fs::canonicalize(&dir)?;
    let (kb, bare, home) = (top.join("kb"), top.join("remote.git"), top.join("home"));
    std::fs::create_dir_all(&bare)?;
    git(&bare, &["init", "--bare", "-q"])?;
    init_repo(&kb, "a", "one\n")?;
    std::fs::create_dir_all(kb.join("inventory/assets"))?;
    git(
        &kb,
        &["remote", "add", "origin", &bare.display().to_string()],
    )?;
    put(
        &home.join(".gitconfig"),
        "[user]\nname = Op\nemail = op@example.invalid\n",
    )?;
    let at = Where {
        kb: kb.clone(),
        run: "r1".into(),
        cwd: kb.clone(),
        session: "s-push-twice".into(),
        clock: None,
        instructions: false,
        work: Vec::new(),
        no_kept: true,
        mode: Some(Mode::Auto),
        settings: None,
    };
    let mut policy = CorePolicy::open(&at.kb, &at.cwd, &at.session, None)?;
    policy.run = Some(at.run.clone());
    let mut set = tool_set(&at, &mut policy);
    set.push.env = env_for(&home);

    let mut engine = Engine::new().0.with_standings(Standings {
        operator: Words::default(),
        ..Standings::default()
    });
    let mut driver = Driver::default();
    driver.push(Event::SessionStart);
    driver.push(Event::Mode(Mode::Auto));
    let mut model = ScriptedModel::default();
    let boxes1 = run_turn(
        &mut driver,
        &mut engine,
        (&mut model, &mut policy, &set),
        ("P1", push_steps()),
        |_| Answer::Once,
    );
    assert_eq!(boxes1.len(), 1);
    assert_eq!(boxes1[0].rung, "publishing");
    let tip1 = git(&kb, &["rev-parse", "refs/heads/main"])?;
    assert_eq!(git(&bare, &["rev-parse", "refs/heads/main"])?, tip1);

    put(&kb.join("a"), "two\n")?;
    git(&kb, &["commit", "-qam", "second commit"])?;
    let tip2 = git(&kb, &["rev-parse", "refs/heads/main"])?;
    assert_ne!(tip1, tip2);
    let boxes2 = run_turn(
        &mut driver,
        &mut engine,
        (&mut model, &mut policy, &set),
        ("P2", push_steps()),
        |_| Answer::Once,
    );
    assert_eq!(boxes2.len(), 1, "moved branch must ask again");
    assert_ne!(boxes1[0].digest, boxes2[0].digest);
    assert_eq!(git(&bare, &["rev-parse", "refs/heads/main"])?, tip2);
    Ok(())
}
