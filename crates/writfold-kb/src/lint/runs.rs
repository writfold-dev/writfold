//! `kb lint` of `.writfold/runs.toml` (#245): the run policy's schema, its
//! keys, and each `close_requires` word, which must be a requirement a
//! close reads the same on every clone (`gates.met`, `gate:<id>`,
//! `step.met`, `step.settled`).
use super::{File, Kind};
use crate::defs::{Check, Problem};
use crate::gate::def::Origin;
use crate::runs::policy::{FILE, parse_policy};
use std::path::Path;
use writfold_core::diag::Report;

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
