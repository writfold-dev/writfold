//! The self-test at session start (#746, RFC 2026-12-19-site-census): run
//! `guard selftest` once when the registrations file or the binary changed
//! since the last whole pass on this clone, so a host that changed is not
//! trusted until it is shown to run. A stamp beside the marks keeps the
//! digest of the registrations file and the identity of the binary that
//! last passed. Nothing changed: nothing runs and nothing is printed. A
//! result that is not whole is one line to the operator (`systemMessage`,
//! which Claude Code shows the operator and does not add to the model's
//! context), under every posture, and a mark that the census reads as a hole.
//! File IO and wording, tested; the findings are the self-test's.
use super::HookOutput;
use crate::guard::selftest::{self, Args};
use crate::workspace::Workspace;
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

const STAMP: &str = "selftest.stamp";

/// The binary's identity: its version, size and modification time. A
/// replaced binary differs even at the same version.
pub fn binary() -> String {
    let version = env!("CARGO_PKG_VERSION");
    let file = std::env::current_exe()
        .ok()
        .and_then(|exe| std::fs::metadata(exe).ok());
    let (len, stamp) = file.map_or((0, 0), |m| {
        let secs = m
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs());
        (m.len(), secs)
    });
    format!("{version}:{len}:{stamp}")
}

fn stamp_path(ws: &Workspace) -> Option<PathBuf> {
    ws.repo
        .as_ref()
        .map(|r| r.git_dir.join("writfold").join(STAMP))
}

/// The registrations file this session was started from: the plugin's own
/// under `CLAUDE_PLUGIN_ROOT`, else the one in the repository above `cwd`.
fn hooks_file(cwd: &Path) -> Option<PathBuf> {
    let from_root = std::env::var_os("CLAUDE_PLUGIN_ROOT")
        .filter(|v| !v.is_empty())
        .map(|root| PathBuf::from(root).join("hooks/hooks.json"));
    let near = cwd
        .ancestors()
        .map(|dir| dir.join("plugins/writfold/hooks/hooks.json"));
    from_root.into_iter().chain(near).find(|f| f.is_file())
}

/// What a start owes: `None` when nothing changed (or nothing can be told),
/// else the line for the operator when the self-test is not whole.
pub fn check(
    ws: &Workspace,
    input: &Map<String, Value>,
    cwd: &Path,
    identity: &str,
) -> Option<String> {
    let stamp = stamp_path(ws)?;
    let file = hooks_file(cwd)?;
    // Where no guard rule applies there is nothing a host could fail to run.
    if crate::guard::rules::dirs(&ws.root, cwd).is_empty() {
        return None;
    }
    let digest = crate::gate::places::digest_file(&file).ok()?;
    let want = format!("hooks {digest}\nbinary {identity}\n");
    if std::fs::read_to_string(&stamp).is_ok_and(|have| have == want) {
        return None;
    }
    let args = Args {
        hooks: Some(file),
        kb: Some(ws.root.clone()),
        cwd: cwd.to_path_buf(),
        json: false,
    };
    let result = selftest::run(&args);
    let whole = result.exit == 0;
    crate::guard::seen::note(
        ws,
        input,
        cwd,
        &format!("site selftest {}", if whole { "whole" } else { "unwhole" }),
    );
    if whole {
        if let Some(dir) = stamp.parent() {
            // Best effort: a stamp that cannot be written only means the
            // next start runs the self-test again.
            #[expect(
                clippy::let_underscore_must_use,
                reason = "best effort; the next start asks again"
            )]
            let _ = std::fs::create_dir_all(dir);
        }
        #[expect(
            clippy::let_underscore_must_use,
            reason = "best effort; the next start asks again"
        )]
        let _ = std::fs::write(&stamp, want);
        return None;
    }
    let findings: Vec<&str> = result
        .stdout
        .lines()
        .filter(|l| !l.contains(" ok ") && !l.starts_with("next:"))
        .take(3)
        .collect();
    Some(format!(
        "Writfold: the hook self-test is not whole: {}; next: fix the registration or reinstall the plugin, then run writfold kb guard selftest",
        findings.join(" | ")
    ))
}

/// The session-start answer with the operator's line added, when there is
/// one. The line goes in `systemMessage`; an answer with no context is made
/// of the message alone.
pub fn with_line(
    out: Result<HookOutput, String>,
    line: Option<String>,
) -> Result<HookOutput, String> {
    let Some(line) = line else {
        return out;
    };
    let mut out = out.unwrap_or_default();
    let mut value: Value = serde_json::from_str(&out.stdout).unwrap_or(Value::Null);
    if !value.is_object() {
        value = Value::Object(Map::new());
    }
    if let Some(map) = value.as_object_mut() {
        map.insert("systemMessage".into(), Value::String(line));
    }
    out.stdout = format!("{value}\n");
    Ok(out)
}
