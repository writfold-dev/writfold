//! The probe a hook answers (#717): `writfold kb guard selftest` runs each
//! registered command with an event that carries `"writfold_probe": true`,
//! and the hook answers with one fixed line and does nothing else: no
//! ledger line, no mark, no log entry, no draft.
use super::HookEnv;
use super::HookOutput;
use crate::guard::{matched, posture};
use crate::workspace::discover_hooked;
use serde_json::{Map, Value};
use std::path::PathBuf;
use writfold_core::site::{self, Posture};

/// The answer's first word.
pub const ANSWER: &str = "writfold-probe/1";

/// Whether an event is a probe.
pub fn is_probe(input: &Map<String, Value>) -> bool {
    input.get("writfold_probe") == Some(&Value::Bool(true))
}

/// Whether the text of an event is a probe.
pub fn is_probe_text(text: &str) -> bool {
    matches!(serde_json::from_str::<Value>(text), Ok(Value::Object(m)) if is_probe(&m))
}

/// The one line: the site, this binary's version, the effective posture,
/// the rules that loaded and the problems that kept others from loading.
pub fn answer(
    event: &str,
    input: &Map<String, Value>,
    env: &HookEnv,
    posture: Posture,
) -> HookOutput {
    let cwd = input
        .get("cwd")
        .and_then(Value::as_str)
        .map_or_else(|| env.cwd.clone(), PathBuf::from);
    let version = env!("CARGO_PKG_VERSION");
    let what = match discover_hooked(env.kb.as_deref(), &cwd) {
        Err(_) => format!("posture={} kb=none", posture.name()),
        Ok(ws) => {
            let (effective, broken) = match posture::read(&ws.root) {
                Ok(Some(file)) => (site::stricter(posture, file.posture), 0),
                Ok(None) => (posture, 0),
                Err(_) => (posture, 1),
            };
            let loaded =
                matched::Loaded::find(&ws.root, &[cwd], env.now.unwrap_or_else(crate::time::now));
            let rules = loaded.as_ref().map_or(0, |l| l.all().count());
            let problems = loaded.as_ref().map_or(0, |l| l.problems.len()) + broken;
            format!(
                "posture={} rules={rules} problems={problems}",
                effective.name()
            )
        }
    };
    HookOutput {
        stdout: format!("{ANSWER} site={event} version={version} {what}\n"),
        stderr: String::new(),
    }
}
