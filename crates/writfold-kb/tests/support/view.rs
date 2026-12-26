//! The facts a screen draws of a plan (#1654) against what `plan status
//! --gates --json` says at the same moment: the steps, standings, flags
//! and gate words, in its order, and no other.
use super::{NOW, TestResult, World};
use serde_json::Value;
use std::path::Path;
use writfold_domain::plan_view::{How, PlanView, Shape, State};
use writfold_kb::Verb;
use writfold_kb::plan::PlanVerb;
use writfold_kb::plan::goal_line;
use writfold_kb::plan::view::{self, From};

pub fn word(state: State) -> &'static str {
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

/// The status rows of kind `step` of `run`, asked from `cwd`. The command
/// refreshes the index.
fn rows(w: &World, run: &str, cwd: &Path) -> TestResult<(String, Vec<Value>)> {
    let mut request = w.request(Verb::Plan(PlanVerb::Status {
        run: Some(run.into()),
        repo: None,
        gates: true,
    }));
    request.cwd = cwd.to_owned();
    request.json = true;
    request.budget = writfold_kb::MAX_BUDGET;
    let (text, _) = w.run(&request)?;
    let answer: Value = serde_json::from_str(&text)?;
    let rows = (answer["rows"].as_array().ok_or("rows")?.iter())
        .filter(|r| r["kind"] == "step")
        .cloned()
        .collect();
    Ok((text, rows))
}

/// A goal's line of the plan is `kb resume`'s plan row, in one line.
fn lined(w: &World, run: &str, cwd: &Path) -> TestResult {
    let mut request = w.request(Verb::Resume {
        run: Some(run.into()),
    });
    request.cwd = cwd.to_owned();
    request.json = true;
    request.budget = writfold_kb::MAX_BUDGET;
    let (text, _) = w.run(&request)?;
    let answer: Value = serde_json::from_str(&text)?;
    let row = (answer["rows"].as_array().ok_or("rows")?.iter()).find(|r| r["kind"] == "plan");
    let ws = writfold_kb::workspace::discover(Some(&w.kb), cwd)?;
    let said = goal_line::read(&ws, cwd, Some(run), NOW).map(|place| place.line);
    let shown = row.map(|row| {
        let (id, text) = (row["id"].as_str(), row["text"].as_str());
        goal_line::line(id.unwrap_or_default(), text.unwrap_or_default())
    });
    assert_eq!(said, shown, "{text}");
    Ok(())
}

/// The view of `run` says what `plan status` says, step by step.
pub fn agreed(w: &World, run: &str, cwd: &Path) -> TestResult<PlanView> {
    lined(w, run, cwd)?;
    let (text, rows) = rows(w, run, cwd)?;
    let from = From {
        kb: Some(&w.kb),
        cwd,
        session: None,
        run: Some(run),
        now: NOW,
        counted: None,
    };
    let view = view::read(&from, true)?;
    let plan = match &view.shape {
        Shape::Plan(plan) => plan,
        // What is no single order has no list here; its rows are each a
        // guess at one.
        Shape::Unreadable { .. } => return Ok(view),
        _ => {
            assert!(rows.is_empty(), "{view:?}: {text}");
            return Ok(view);
        }
    };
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
        let all = row["flags"].as_array().ok_or("flags")?;
        let flags: Vec<&str> = (all.iter())
            .filter_map(Value::as_str)
            .filter(|f| !matches!(*f, "skipped" | "stale"))
            .collect();
        assert_eq!(flags, step.flags, "{text}");
        assert_eq!(all.contains(&"stale".into()), step.stale, "{text}");
        let said: Vec<(&str, &str)> = (row["more"].as_array().ok_or("more")?.iter())
            .filter(|m| m["label"] == "gate")
            .filter_map(|m| {
                let id = m["text"].as_str()?.split(' ').next()?;
                Some((id, m["status"].as_str()?))
            })
            .collect();
        if status == "skipped" {
            assert!(said.is_empty(), "{text}");
        } else {
            let ours: Vec<(&str, &str)> = (step.gates.iter())
                .map(|g| (g.id.as_str(), word(g.state)))
                .collect();
            assert_eq!(said, ours, "{}: {text}", step.path);
        }
    }
    Ok(view)
}
