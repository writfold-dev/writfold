//! One-file publication and same-clone races for `plan revise` (#110).
//! Start with both kinds of closed step. Neither their bytes nor any other
//! part of the recorded history may be replaced by a change of route.
mod checklist;
#[path = "plan_revision_faults/interrupted.rs"]
mod interrupted;
#[path = "plan_revision_faults/races.rs"]
mod races;
mod support;

use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use support::{TestResult, World, world};
use writfold_kb::error::KbError;
use writfold_kb::gate::receipt::canonical;
use writfold_kb::plan::PlanVerb;
use writfold_kb::write::atomic::digest;
use writfold_kb::{Request, Verb};

const RUN: &str = "run-20261101T090000Z-a1b2c3";
const ORIGINAL: [&str; 4] = ["work", "build", "check", "ship"];
const REVISED: [&str; 4] = ["work", "check", "build", "ship"];
const OTHER: [&str; 4] = ["work", "ship", "build", "check"];

fn advance() -> Verb {
    Verb::Plan(PlanVerb::Advance {
        run: Some(RUN.into()),
        repo: None,
    })
}

fn skip() -> Verb {
    Verb::Plan(PlanVerb::Skip {
        run: Some(RUN.into()),
        repo: None,
        by: "owner".into(),
        reason: "already covered".into(),
    })
}

fn revise(parent: &str, order: [&str; 4]) -> Verb {
    Verb::Plan(PlanVerb::Revise {
        run: RUN.into(),
        parent: parent.into(),
        steps: order
            .iter()
            .map(|name| format!("change#1/{name}"))
            .collect(),
        reason: "try the alternative order".into(),
        by: "reviewer".into(),
        repo: None,
    })
}

fn check(request: &Request, expected: u8) -> TestResult {
    let (text, exit) = match writfold_kb::run(request) {
        Ok(out) => (out.text, out.exit),
        Err(e @ KbError::Refused(_)) => (e.to_string(), e.exit_code()),
        Err(other) => return Err(other.into()),
    };
    assert_eq!(exit, expected, "{:?}: {text}", request.verb);
    Ok(())
}

fn planned() -> TestResult<World> {
    planned_with(world(&[])?, "")
}

fn planned_with(w: World, gates: &str) -> TestResult<World> {
    let plans = w.kb.join(".writfold/plans");
    fs::create_dir_all(&plans)?;
    fs::write(
        plans.join("change.toml"),
        format!(
            r#"schema = "writfold-plan/1"
name = "change"
steps = ["intake:", "old:", "work:{gates}", "build:{gates}", "check:", "ship:"]
"#
        ),
    )?;
    fs::write(
        plans.join("side.toml"),
        "schema = \"writfold-plan/1\"\nname = \"side\"\nsteps = [\"only:\"]\n",
    )?;
    let set = Verb::Plan(PlanVerb::Set {
        run: Some(RUN.into()),
        repo: None,
        template: Some("change".into()),
        from: None,
    });
    for verb in [set, advance(), skip()] {
        let req = if matches!(verb, Verb::Plan(PlanVerb::Skip { .. })) {
            w.operator_request(verb)
        } else {
            w.request(verb)
        };
        check(&req, 0)?;
    }
    Ok(w)
}

/// Check the entire fold, not just the current path (shared by both proposals).
fn parent(w: &World, order: [&str; 4]) -> TestResult<String> {
    let mut request = w.request(Verb::Plan(PlanVerb::Status {
        run: Some(RUN.into()),
        repo: None,
        gates: false,
    }));
    request.json = true;
    let (text, exit) = w.run(&request)?;
    assert_eq!(exit, 0, "{text}");
    let status: Value = serde_json::from_str(&text)?;
    assert_eq!(status["trailer"]["counts"]["invalid"], 0, "{text}");
    let steps: Vec<_> = status["rows"]
        .as_array()
        .ok_or("rows")?
        .iter()
        .filter(|r| r["kind"] == "step")
        .collect();
    assert_eq!(steps.len(), 6, "{text}");
    let names = ["intake", "old"].into_iter().chain(order);
    let states = ["done", "skipped", "current", "later", "later", "later"];
    for ((row, name), state) in steps.iter().zip(names).zip(states) {
        assert_eq!(row["id"], format!("change#1/{name}"), "{text}");
        assert_eq!(row["status"], state, "{text}");
    }
    let token = status["trailer"]["parent"]
        .as_str()
        .ok_or("missing trailer.parent")?;
    let hex = token.strip_prefix("sha256:").ok_or("parent algorithm")?;
    assert!(
        hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()),
        "{token}"
    );
    Ok(token.into())
}

type Files = BTreeMap<PathBuf, Vec<u8>>;

/// Include snapshots, pins, the sidecar and working templates, but not the
/// derived index. A missing directory or unreadable file is a test error.
fn files(w: &World) -> TestResult<Files> {
    let mut out = Files::new();
    let mut dirs = vec![w.kb.clone()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir)? {
            let path = entry?.path();
            if path == w.kb.join(".git") {
                continue;
            }
            if path.is_dir() {
                dirs.push(path);
            } else {
                out.insert(path.clone(), fs::read(path)?);
            }
        }
    }
    Ok(out)
}

fn additions(w: &World, before: &Files) -> TestResult<Files> {
    let mut after = files(w)?;
    for (path, bytes) in before {
        assert_eq!(
            after.remove(path).as_ref(),
            Some(bytes),
            "{} changed",
            path.display()
        );
    }
    Ok(after)
}

/// One new record, named by the digest of its canonical body.
fn revision(w: &World, added: &Files, parent: &str) -> TestResult<String> {
    assert_eq!(added.len(), 1, "{:?}", added.keys());
    let (path, bytes) = added.first_key_value().ok_or("no revision")?;
    let mut record: Value = serde_json::from_slice(bytes)?;
    assert_eq!(record["schema"], "writfold-plan-revision/1");
    assert_eq!(record["run"], RUN);
    assert_eq!(record["parent"], parent);
    assert_eq!(record["by"], "reviewer");
    assert_eq!(record["reason"], "try the alternative order");
    let claimed = record
        .as_object_mut()
        .ok_or("revision")?
        .remove("digest")
        .ok_or("digest")?;
    let hex = digest(canonical(&record).as_bytes());
    assert_eq!(claimed, format!("sha256:{hex}"));
    assert_eq!(
        *path,
        w.kb.join(format!("runs/{RUN}/plan/revise-{hex}.json"))
    );
    Ok(format!("sha256:{hex}"))
}
