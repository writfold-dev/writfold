//! The facts a screen draws of a run's plan (#1654): the steps, standings,
//! flags and gate words of `plan status --gates --json`, in its order, read
//! over the stored index without writing it.
mod support;

use serde_json::Value;
use std::path::Path;
use support::{NOW, TestResult, World, git, world};
use writfold_domain::plan_view::{Closed, How, Index, Plan, PlanView, Shape, State};
use writfold_kb::Verb;
use writfold_kb::gate::statement::Kind;
use writfold_kb::gate::{GateVerb, Say};
use writfold_kb::plan::PlanVerb;
use writfold_kb::plan::view::{self, From};

const RUN: &str = "run-20261101T090000Z-a1b2c3";

fn put(path: &Path, text: &str) -> TestResult {
    std::fs::create_dir_all(path.parent().ok_or("parent")?)?;
    std::fs::write(path, text)?;
    Ok(())
}

fn gate_toml(id: &str, argv: &str, timeout: u32) -> String {
    format!(
        "schema = \"writfold-gate/1\"\nid = \"{id}\"\nversion = 1\nclass = \"mechanical\"\nargv = [{argv}]\ntimeout_seconds = {timeout}\nscope = [\"src/**\"]\n"
    )
}

const REVIEW: &str = "schema = \"writfold-gate/1\"\nid = \"review\"\nversion = 1\nclass = \"attested\"\nscope = [\"src/**\"]\n";

/// A world with a KB that holds gates and a template `change`.
fn defined() -> TestResult<World> {
    let w = world(&[])?;
    let gates = w.kb.join(".writfold/gates");
    put(&gates.join("unit.toml"), &gate_toml("unit", "\"true\"", 30))?;
    put(
        &gates.join("broken.toml"),
        &gate_toml("broken", "\"false\"", 30),
    )?;
    put(
        &gates.join("slow.toml"),
        &gate_toml("slow", "\"sleep\", \"5\"", 1),
    )?;
    put(&gates.join("review.toml"), REVIEW)?;
    put(
        &w.kb.join(".writfold/plans/change.toml"),
        "schema = \"writfold-plan/1\"\nname = \"change\"\ndescription = \"a change of the code\"\nsteps = [\"research: unit\", \"design: review\", \"implement: unit\", \"review: unit review broken slow\", \"docs: unit\"]\n",
    )?;
    Ok(w)
}

fn run() -> Option<String> {
    Some(RUN.into())
}

fn verb(w: &World, verb: Verb) -> TestResult {
    let (text, exit) = w.run(&w.request(verb))?;
    assert!(exit == 0 || exit == 2, "{exit}: {text}");
    Ok(())
}

fn set(w: &World) -> TestResult {
    verb(
        w,
        Verb::Plan(PlanVerb::Set {
            template: Some("change".into()),
            from: None,
            run: run(),
            repo: Some(w.code.clone()),
        }),
    )
}

fn advance(w: &World) -> TestResult {
    verb(
        w,
        Verb::Plan(PlanVerb::Advance {
            run: run(),
            repo: Some(w.code.clone()),
        }),
    )
}

fn skip(w: &World) -> TestResult {
    verb(
        w,
        Verb::Plan(PlanVerb::Skip {
            reason: "no interface changes".into(),
            by: "you".into(),
            run: run(),
            repo: Some(w.code.clone()),
        }),
    )
}

fn gate(w: &World, id: &str) -> TestResult {
    let verb = GateVerb::Run {
        id: id.into(),
        run: run(),
        repo: Some(w.code.clone()),
        record: None,
        base: None,
    };
    w.run(&w.request(Verb::Gate(verb)))?;
    Ok(())
}

fn attest(w: &World) -> TestResult {
    let say = Say {
        kind: Kind::Attested,
        id: "review".into(),
        text: "read the change".into(),
        by: "owner".into(),
        run: run(),
        repo: Some(w.code.clone()),
    };
    verb(w, Verb::Gate(GateVerb::Say(say)))
}

fn read(w: &World, judge: bool) -> TestResult<PlanView> {
    let from = From {
        kb: Some(&w.kb),
        cwd: &w.code,
        session: None,
        run: Some(RUN),
        now: NOW,
    };
    Ok(view::read(&from, judge)?)
}

fn plan_of(view: &PlanView) -> TestResult<&Plan> {
    match &view.shape {
        Shape::Plan(plan) => Ok(plan),
        other => Err(format!("no plan: {other:?}").into()),
    }
}

fn word(state: State) -> &'static str {
    match state {
        State::Open => "open",
        State::Satisfied => "satisfied",
        State::Stale => "stale",
        State::Failed => "failed",
        State::Unknown => "unknown",
        State::Attested => "attested",
        State::Waived => "waived",
        State::Undefined => "undefined",
        State::Later => "later",
        State::Judging => "judging",
    }
}

/// The view says what `plan status --gates --json` says, step by step.
/// The command refreshes the index; the view is read after it.
fn agreed(w: &World) -> TestResult<PlanView> {
    let mut request = w.request(Verb::Plan(PlanVerb::Status {
        run: run(),
        repo: Some(w.code.clone()),
        gates: true,
    }));
    request.json = true;
    request.budget = writfold_kb::MAX_BUDGET;
    let (text, _) = w.run(&request)?;
    let answer: Value = serde_json::from_str(&text)?;
    let rows: Vec<&Value> = (answer["rows"].as_array().ok_or("rows")?.iter())
        .filter(|r| r["kind"] == "step")
        .collect();
    let view = read(w, true)?;
    let plan = plan_of(&view)?;
    assert_eq!(rows.len(), plan.steps.len(), "{text}");
    for (row, step) in rows.iter().zip(&plan.steps) {
        assert_eq!(row["id"], step.path.as_str(), "{text}");
        let status = match step.how {
            How::Later => "later",
            How::Current => "current",
            How::Done { .. } => "done",
            How::Skipped { .. } => "skipped",
        };
        assert_eq!(row["status"], status, "{text}");
        let flags: Vec<&str> = (row["flags"].as_array().ok_or("flags")?.iter())
            .filter_map(Value::as_str)
            .filter(|f| !matches!(*f, "skipped" | "stale"))
            .collect();
        assert_eq!(flags, step.flags, "{text}");
        let stale = row["flags"]
            .as_array()
            .ok_or("flags")?
            .contains(&"stale".into());
        assert_eq!(stale, step.stale, "{text}");
        let said: Vec<(&str, &str)> = (row["more"].as_array().ok_or("more")?.iter())
            .filter(|m| m["label"] == "gate")
            .filter_map(|m| {
                let id = m["text"].as_str()?.split(' ').next()?;
                Some((id, m["status"].as_str()?))
            })
            .collect();
        if status == "skipped" {
            assert!(said.is_empty());
        } else {
            let ours: Vec<(&str, &str)> = (step.gates.iter())
                .map(|g| (g.id.as_str(), word(g.state)))
                .collect();
            assert_eq!(said, ours, "{}: {text}", step.path);
        }
    }
    Ok(view)
}

#[test]
fn every_standing_of_a_step_and_a_gate_is_the_one_status_says() -> TestResult {
    let w = defined()?;
    set(&w)?;
    agreed(&w)?;
    gate(&w, "unit")?;
    advance(&w)?;
    skip(&w)?;
    gate(&w, "unit")?;
    advance(&w)?;
    let view = agreed(&w)?;
    let plan = plan_of(&view)?;
    assert_eq!(plan.place(), Some((4, 5)));
    assert_eq!(plan.templates, ["change"]);
    assert!(plan.judged);
    assert!(matches!(
        &plan.steps[0].how,
        How::Done {
            closed: Closed::Passed,
            ..
        }
    ));
    assert!(matches!(
        &plan.steps[1].how,
        How::Skipped { reason, by, .. } if reason == "no interface changes" && by == "you"
    ));
    let review = &plan.steps[3];
    assert_eq!(review.how, How::Current);
    let states: Vec<State> = review.gates.iter().map(|g| g.state).collect();
    assert_eq!(states[1], State::Open);
    assert!(review.next.is_some(), "{review:?}");
    assert_eq!(plan.steps[4].gates[0].state, State::Later);
    let ran = plan.steps[2].gates[0].ran.as_ref().ok_or("no receipt")?;
    assert_eq!(
        (ran.argv.clone(), ran.exit),
        (vec!["true".to_owned()], Some(0))
    );

    // A command that fails and one that gives no verdict.
    gate(&w, "broken")?;
    gate(&w, "slow")?;
    attest(&w)?;
    let view = agreed(&w)?;
    let review = &plan_of(&view)?.steps[3];
    let states: Vec<State> = review.gates.iter().map(|g| g.state).collect();
    assert_eq!(
        states,
        [
            State::Satisfied,
            State::Attested,
            State::Failed,
            State::Unknown
        ]
    );
    assert_eq!(
        review.gates[3].ran.as_ref().map(|r| r.ending.as_str()),
        Some("timeout")
    );

    // What is done and no longer holds is stale, and says how it stood.
    put(&w.code.join("src/ledger.rs"), "pub fn changed() {}\n")?;
    let view = agreed(&w)?;
    let plan = plan_of(&view)?;
    assert!(plan.steps[2].stale);
    assert_eq!(plan.steps[2].gates[0].state, State::Stale);
    assert_eq!(plan.steps[2].gates[0].at_close, Some(Closed::Passed));
    assert_eq!(plan.counts.stale, 2);
    Ok(())
}

#[test]
fn the_first_frame_names_the_gates_and_judges_none() -> TestResult {
    let w = defined()?;
    set(&w)?;
    agreed(&w)?;
    let view = read(&w, false)?;
    let plan = plan_of(&view)?;
    assert!(!plan.judged);
    assert_eq!(plan.steps[0].gates[0].state, State::Judging);
    assert_eq!(plan.steps[4].gates[0].state, State::Later);
    Ok(())
}

#[test]
fn the_words_of_a_plan_that_is_over() -> TestResult {
    let w = defined()?;
    put(
        &w.kb.join(".writfold/plans/change.toml"),
        "schema = \"writfold-plan/1\"\nname = \"change\"\nsteps = [\"one: unit\", \"two: unit\"]\n",
    )?;
    set(&w)?;
    gate(&w, "unit")?;
    advance(&w)?;
    skip(&w)?;
    let view = agreed(&w)?;
    assert_eq!(plan_of(&view)?.word, "complete-with-exceptions");
    assert_eq!(plan_of(&view)?.place(), None);
    assert_eq!(plan_of(&view)?.counts.skipped, 1);
    put(&w.code.join("src/ledger.rs"), "pub fn changed() {}\n")?;
    let view = agreed(&w)?;
    assert_eq!(plan_of(&view)?.word, "complete-stale");
    Ok(())
}

#[test]
fn a_loop_says_its_round_and_when_no_round_is_left() -> TestResult {
    let w = defined()?;
    put(
        &w.kb.join(".writfold/plans/attempt.toml"),
        "schema = \"writfold-plan/1\"\nname = \"attempt\"\nsteps = [\"try: review\"]\n",
    )?;
    put(
        &w.kb.join(".writfold/plans/change.toml"),
        "schema = \"writfold-plan/1\"\nname = \"change\"\nsteps = [\"converge: broken loop=attempt max=2\"]\n",
    )?;
    set(&w)?;
    let view = agreed(&w)?;
    let steps = &plan_of(&view)?.steps;
    assert_eq!((steps[0].depth, steps[0].round), (1, Some(1)));
    let rounds = steps[1].rounds.ok_or("no rounds")?;
    assert_eq!((rounds.round, rounds.max, rounds.spent), (1, 2, false));
    attest(&w)?;
    advance(&w)?;
    gate(&w, "broken")?;
    verb(
        &w,
        Verb::Plan(PlanVerb::Again {
            run: run(),
            repo: Some(w.code.clone()),
        }),
    )?;
    attest(&w)?;
    advance(&w)?;
    gate(&w, "broken")?;
    let view = agreed(&w)?;
    let steps = &plan_of(&view)?.steps;
    assert!(steps[0].superseded, "{steps:?}");
    let last = steps.last().ok_or("no step")?;
    assert!(last.rounds.ok_or("no rounds")?.spent, "{last:?}");
    Ok(())
}

#[test]
fn a_run_with_no_plan_names_the_templates_and_no_run_is_said() -> TestResult {
    let w = defined()?;
    let view = read(&w, true)?;
    // The index was never built here: the fold alone is read.
    assert_eq!(view.index, Index::Unread);
    w.run(&w.request(Verb::IndexRebuild))?;
    let view = read(&w, true)?;
    let Shape::NoPlan { templates } = &view.shape else {
        return Err(format!("{view:?}").into());
    };
    assert_eq!(templates.len(), 1);
    assert_eq!(templates[0].steps.len(), 5);
    assert_eq!(templates[0].description, "a change of the code");
    let from = From {
        kb: Some(&w.kb),
        cwd: &w.code,
        session: None,
        run: Some("run-20000101T000000Z-000000"),
        now: NOW,
    };
    assert_eq!(view::read(&from, true)?.shape, Shape::NoRun);
    Ok(())
}

/// Every file of the Git directory's `writfold` folder: the index, its
/// pointer and what stands beside them.
fn index_files(w: &World) -> TestResult<Vec<(String, Vec<u8>)>> {
    let git_dir = git(&w.kb, &["rev-parse", "--absolute-git-dir"])?;
    let dir = Path::new(&git_dir).join("writfold");
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        if path.is_file() && (name.ends_with(".sqlite") || name.starts_with("index")) {
            found.push((name.to_owned(), std::fs::read(&path)?));
        }
    }
    found.sort();
    Ok(found)
}

#[test]
fn a_read_writes_no_index_and_says_how_far_behind_it_is() -> TestResult {
    let w = defined()?;
    set(&w)?;
    agreed(&w)?;
    put(
        &w.kb.join("notes/new.md"),
        "# A note written after the index\n",
    )?;
    let before = index_files(&w)?;
    assert!(!before.is_empty());
    let view = read(&w, true)?;
    assert_eq!(view.index, Index::Behind(1));
    assert_eq!(plan_of(&view)?.steps.len(), 5);
    assert_eq!(index_files(&w)?, before);
    Ok(())
}

#[test]
fn a_reader_beside_a_writer_fails_neither() -> TestResult {
    let w = defined()?;
    set(&w)?;
    agreed(&w)?;
    std::thread::scope(|scope| -> TestResult {
        let writer = scope.spawn(|| -> Result<(), String> {
            for n in 0..10 {
                put(&w.kb.join(format!("notes/n{n}.md")), "# a note\n")
                    .map_err(|e| e.to_string())?;
                verb(&w, Verb::IndexRebuild).map_err(|e| e.to_string())?;
            }
            Ok(())
        });
        while !writer.is_finished() {
            let view = read(&w, true)?;
            assert!(!matches!(view.shape, Shape::Unreadable { .. }), "{view:?}");
        }
        writer.join().map_err(|_| "the writer panicked")??;
        Ok(())
    })
}
