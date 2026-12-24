//! `handoff check` and `handoff receive` (#57, #376): parsing only.
use super::args::Common;
use super::writes::{get, need};
use std::path::PathBuf;
use writfold_kb::Verb;
use writfold_kb::handoff::receive::Receive;

const USAGE: &str = "usage: handoff check --policy REV --candidate REV [--run ID] [--repo DIR] [--base REV] [--about NAME=VALUE]… | handoff receive --protected REF --old OLD --candidate NEW [--repo DIR] [--project NAME] [--objects DIR] [--base REV]";

/// The typed `handoff` verb, or why the arguments do not name one.
pub fn verb(common: &Common, positional: &[String]) -> Result<Verb, String> {
    match positional {
        [check] if check == "check" => {
            let wrong = ["protected", "old", "objects"]
                .into_iter()
                .find(|f| get(common, f).is_some());
            if let Some(flag) = wrong.or(common.project.as_ref().map(|_| "project")) {
                return Err(format!(
                    "handoff check takes no --{flag}: that is handoff receive"
                ));
            }
            Ok(Verb::Handoff {
                policy: need(common, "handoff check", "policy")?,
                candidate: need(common, "handoff check", "candidate")?,
                run: get(common, "run"),
                repo: get(common, "repo").map(PathBuf::from),
                base: get(common, "base"),
                about: common.about.clone(),
            })
        }
        [receive] if receive == "receive" => {
            if common.cursor.is_some() {
                return Err("handoff receive opens a fresh run; it cannot resume a cursor".into());
            }
            if !common.about.is_empty() {
                return Err("handoff receive takes no --about yet: it does not accept a gate about something the caller names".into());
            }
            for wrong in ["policy", "run"] {
                if get(common, wrong).is_some() {
                    return Err(format!(
                        "handoff receive takes no --{wrong}: it reads the policy from --protected and runs the gates into a run of its own"
                    ));
                }
            }
            Ok(Verb::HandoffReceive(Receive {
                protected: need(common, "handoff receive", "protected")?,
                old: need(common, "handoff receive", "old")?,
                candidate: need(common, "handoff receive", "candidate")?,
                base: get(common, "base"),
                repo: get(common, "repo").map(PathBuf::from),
                project: common.project.clone(),
                objects: get(common, "objects").map(PathBuf::from),
            }))
        }
        _ => Err(USAGE.into()),
    }
}
