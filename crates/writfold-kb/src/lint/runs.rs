//! `kb lint` of `.writfold/runs.toml` (#245): the run policy's schema, its
//! keys, and each `close_requires` word, which must be a requirement a
//! close reads the same on every clone (`gates.met`, `gate:<id>`,
//! `step.met`, `step.settled`).
use super::{File, Kind};
use crate::defs::{Check, Problem};
use crate::gate::def::Origin;
use crate::runs::policy::{FILE, parse_policy};
use std::path::Path;
use writfold_sources::diag::Report;

/// The run policy's faults: the shared TOML reader's, then the policy's own.
pub fn report(text: &str) -> Report {
    let mut c = Check::read(FILE, text, "the run policy");
    // Syntax faults are the shared reader's, already in `c`.
    if crate::gate::toml::parse(text).is_ok()
        && let Err(why) = parse_policy(text)
    {
        let code = if why.contains("unknown requirement") {
            "value.unknown"
        } else {
            "value.form"
        };
        c.error(code, None, why).help(
            "schema = \"writfold-run-policy/1\" and close_requires = [\"gates.met\" | \"gate:<id>\" | \"step.met\" | \"step.settled\"]".to_owned(),
        );
    }
    c.sink.report()
}

/// The KB root's run policy, when it exists.
pub fn file(kb: &Path) -> Option<File> {
    let path = kb.join(FILE);
    if !path.is_file() {
        return None;
    }
    let (text, report) = match crate::defs::read_text(&path, FILE) {
        Ok(text) => {
            let report = report(&text);
            (text, report)
        }
        Err(Problem { report, .. }) => (String::new(), report),
    };
    Some(File {
        kind: Kind::RunPolicy,
        origin: Origin::Kb,
        dir: kb.join(".writfold"),
        stem: "runs".into(),
        shown: FILE.into(),
        text,
        report,
    })
}

/// Whether a string looks like a host-local absolute filesystem path.
fn looks_absolute(value: &str) -> bool {
    value.starts_with('/')
        || value.starts_with("\\\\")
        || value
            .as_bytes()
            .get(1..3)
            .is_some_and(|s| s == b":\\" || s == b":/")
            && value.as_bytes()[0].is_ascii_alphabetic()
}

/// Warn when a tracked file under a run (`writfold-run.json` or `state/*.json`)
/// holds an absolute machine path (#1776).
pub(super) fn check_run_paths(kb: &Path, all: &mut [File]) {
    for file in all.iter_mut() {
        let Some(rp) = crate::layout::split_run_path(&file.shown) else {
            continue;
        };
        if rp.rest != "manifest.json" {
            continue;
        }
        let sidecar_path = kb.join(rp.dir).join(crate::runs::SIDECAR);
        let Ok(text) = crate::files::text(sidecar_path) else {
            continue;
        };
        let Ok(serde_json::Value::Object(map)) = serde_json::from_str(&text) else {
            continue;
        };
        if let Some(wt) = map.get("worktree").and_then(serde_json::Value::as_str)
            && looks_absolute(wt)
        {
            let mut sink = crate::defs::Sink::new(&file.shown, &file.text);
            sink.push(
                writfold_sources::diag::Severity::Warning,
                "run.machine-path",
                None,
                format!(
                    "run {} stores an absolute machine path ({wt}) in tracked {}; bind work trees locally with `writfold kb migrate` or `resume --here`",
                    rp.id,
                    crate::runs::SIDECAR
                ),
            );
            file.report.extend(sink.report());
        }
    }
}
