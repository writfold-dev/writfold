//! Scripted acceptance tests for Who said it, wiring 2 (#1847, RFC 2026-12-26-who-said-it):
//! - A model's waiver through `kb` raises the operator confirmation box (`Decision::Ask` with `owes`).
//! - A waiver filed as model (e.g. in `open` mode with `claims.answered == false`) or unwitnessed
//!   (plain shell with no marker) is recorded with its author and leaves the stop rule refused.
//! - Answering yes on the box (`claims.answered == true`) or typing `/kb gate waive ...` records
//!   an `operator` statement (`answer` / `typed`), making the stop rule pass.
use super::*;
use writfold_harness::claim::Claims;
use writfold_harness::tool::{Allowed, Tool};
use writfold_harness::wants::{Act, At, Places, Want};
use writfold_kb::gate::statement::Kind as StmtKind;
use writfold_kb::gate::{GateVerb, Say};

const FAIL_UNIT: &str = "schema = \"writfold-gate/1\"\nid = \"unit\"\nversion = 1\nclass = \"mechanical\"\nargv = [\"false\"]\ntimeout_seconds = 30\nscope = [\"src/a.rs\"]\n";
const STOP_GATES: &str = "schema = \"writfold-guard-rule/1\"\nid = \"stop-needs-gates\"\nevent = \"stop\"\nrequire = [\"gates.met\"]\naction = \"block\"\nlimit = 1\n";

struct AllowAll;
impl Places for AllowAll {
    fn path(&self, _: AgentId, path: &str) -> (At, Vec<String>) {
        (At::Tree, vec![path.to_owned()])
    }
    fn reading(&self, _: AgentId, path: &str) -> (At, Vec<String>) {
        (At::Tree, vec![path.to_owned()])
    }
    fn barred(&self, _: AgentId, _: &str) -> Option<String> {
        None
    }
}

fn setup_stop_world(name: &str) -> TestResult<(writfold_runtime::testdir::Dir, PathBuf, String)> {
    let (dir, at) = kb(name)?;
    std::fs::remove_file(at.join(".writfold/guards/guidelines-first.toml"))?;
    std::fs::remove_file(at.join(".writfold/guards/no-push.toml"))?;
    std::fs::create_dir_all(at.join(".writfold/gates"))?;
    std::fs::write(at.join(".writfold/gates/unit.toml"), FAIL_UNIT)?;
    std::fs::write(
        at.join(".writfold/guards/stop-needs-gates.toml"),
        STOP_GATES,
    )?;
    for args in [
        &["add", "-A"][..],
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=t@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-qm",
            "seed",
        ][..],
    ] {
        let ok = Process::new("git").arg("-C").arg(&at).args(args).status()?;
        assert!(ok.success(), "git {args:?}");
    }
    // Open a run and make it current.
    let ck = writfold_kb::run(&writfold_kb::Request {
        verb: writfold_kb::Verb::Write(writfold_kb::write::Write::Checkpoint(
            writfold_kb::write::run::Checkpoint {
                note: "begin".into(),
                run: None,
                new_run: Some(writfold_kb::write::run::NewRun {
                    project: "demo".into(),
                    task: "verify author stop".into(),
                    mode: None,
                    key: None,
                }),
                artifacts: Vec::new(),
            },
        )),
        kb: Some(at.clone()),
        cwd: at.clone(),
        budget: writfold_kb::DEFAULT_BUDGET,
        cursor: None,
        json: false,
        now: None,
        probe: writfold_kb::write::no_probe,
        contain: Default::default(),
    })?;
    assert_eq!(ck.exit, 0, "{}", ck.text);
    indexed(&at)?;
    let run_id = std::fs::read_to_string(at.join(".git/writfold/current-run"))?
        .trim()
        .to_owned();
    Ok((dir, at, run_id))
}

fn stop_verdict(policy: &mut CorePolicy) -> Verdict {
    policy.consult(Asked {
        site: Site::Stop,
        agent: AgentId::MAIN,
        call: None,
        outcome: None,
        said: None,
    })
}

fn kb_tool(at: &Path, session: &str) -> crate::tools::Kb {
    crate::tools::Kb {
        kb: at.to_path_buf(),
        cwd: at.to_path_buf(),
        session: session.to_owned(),
        trees: crate::trees::Trees::of(at, session),
        roots: Default::default(),
        stops: Default::default(),
        names: Default::default(),
    }
}

#[test]
fn model_waiver_raises_box_and_stop_stays_refused_until_operator_yes() -> TestResult {
    let (_dir, at, run_id) = setup_stop_world("author-box")?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    assert_eq!(stop_verdict(&mut policy).decision, Decision::Deny);

    let line = format!("gate waive unit --reason \"flaky, unrelated\" --run {run_id}");
    let waive_call = call(1, "kb", Kind::Kb, &line);

    // 1. PreTool raises the operator confirmation box with `owes` set.
    let pre = ask(&mut policy, Site::PreTool, &waive_call);
    assert_eq!(pre.decision, Decision::Ask, "{}", pre.reason);
    assert!(
        pre.reason.contains("this becomes your waiver"),
        "{}",
        pre.reason
    );
    assert!(
        pre.parts.as_ref().and_then(|p| p.owes.as_ref()).is_some(),
        "must set owes so session approvals never satisfy it"
    );

    // 2. Filed without operator answer (e.g. open mode): recorded as model/harness, stop stays refused.
    let tool = kb_tool(&at, "s1");
    let mut open_allowed = Allowed::host(vec![Want::tree(Act::Gate)]);
    open_allowed.open = true;
    open_allowed.answered = false;
    let claims = Claims::new(&waive_call, &open_allowed, &AllowAll);
    let out = tool.run(&waive_call, &claims, &mut |_| {});
    assert_eq!(
        out.status,
        writfold_harness::tool::Status::Ok,
        "{}",
        out.text
    );
    assert_eq!(
        stop_verdict(&mut policy).decision,
        Decision::Deny,
        "model waiver must not clear stop gate"
    );

    // 3. Filed with operator box yes (`answered = true, open = false`): recorded as operator/answer, stop passes.
    let mut box_allowed = Allowed::host(vec![Want::tree(Act::Gate)]);
    box_allowed.answered = true;
    box_allowed.open = false;
    let claims = Claims::new(&waive_call, &box_allowed, &AllowAll);
    let out = tool.run(&waive_call, &claims, &mut |_| {});
    assert_eq!(
        out.status,
        writfold_harness::tool::Status::Ok,
        "{}",
        out.text
    );
    assert_eq!(
        stop_verdict(&mut policy).decision,
        Decision::Pass,
        "operator answer waiver must satisfy stop gate"
    );
    Ok(())
}

#[test]
fn unwitnessed_cli_waiver_leaves_stop_refused_and_slash_kb_typed_clears_it() -> TestResult {
    let (_dir, at, run_id) = setup_stop_world("author-unwitnessed")?;
    let mut policy = CorePolicy::open(&at, &at, "s2", None)?;

    // 1. Plain CLI command with no marker -> unwitnessed/none, stop stays refused.
    let out = writfold_kb::run(&writfold_kb::Request {
        verb: writfold_kb::Verb::Gate(GateVerb::Say(Say {
            kind: StmtKind::Waived,
            id: "unit".into(),
            text: "plain shell waiver".into(),
            by: "operator".into(),
            run: Some(run_id.clone()),
            repo: Some(at.clone()),
        })),
        kb: Some(at.clone()),
        cwd: at.clone(),
        budget: writfold_kb::DEFAULT_BUDGET,
        cursor: None,
        json: false,
        now: None,
        probe: writfold_kb::write::no_probe,
        contain: Default::default(),
    })?;
    assert_eq!(out.exit, 0, "{}", out.text);
    assert_eq!(
        stop_verdict(&mut policy).decision,
        Decision::Deny,
        "unwitnessed waiver must not clear stop gate"
    );

    // 2. Operator `/kb gate waive ...` -> operator/typed, stop passes.
    let tool = kb_tool(&at, "s2");
    let (typed_out, exit) = tool.look(&format!(
        "gate waive unit --reason \"typed by operator\" --run {run_id}"
    ))?;
    assert_eq!(exit, 0, "{typed_out}");
    assert_eq!(
        stop_verdict(&mut policy).decision,
        Decision::Pass,
        "operator /kb typed waiver must satisfy stop gate"
    );
    Ok(())
}
