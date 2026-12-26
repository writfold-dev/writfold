//! Where a report of shell-written files is read (RFC
//! 2026-12-19-shell-written-files): `guard log` counts, per rule, the
//! calls with unjudged writes and how many of them the rule would have
//! refused; `guard status` flags the rule `!unjudged-write` for the
//! current session; `kb check` (area `hooks`) lists them per retained
//! session and exits 2 on one a rule would have refused, or on a call
//! whose report is `unknown`, and on a state file no report removed. A
//! state older than the retained window is removed there. Each count is
//! over the `"event": "after"` entries of the guard log, which no other
//! count includes.
use crate::guard::log;
use crate::workspace::Workspace;
use serde_json::Value;
use std::collections::BTreeMap;

/// A state this old with no report is a call nobody reported, not one
/// still running, in seconds.
const ORPHAN: i64 = 3600;
/// The retained window: an older state is removed.
const RETAINED: i64 = 14 * 24 * 3600;

/// Whether a log entry is a report of a shell call's writes.
pub fn is_after(entry: &Value) -> bool {
    entry["event"] == "after"
}

/// What the reports of some calls say.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Counts {
    /// Reports with files the rule did not judge.
    pub unjudged: usize,
    /// Of those, the ones the rule would have refused.
    pub would: usize,
    /// Reports of a call whose writes could not be told.
    pub unknown: usize,
}

impl Counts {
    pub fn of<'a>(entries: impl Iterator<Item = &'a Value>) -> Self {
        let mut out = Counts::default();
        for e in entries.filter(|e| is_after(e)) {
            if e["paths"].is_null() {
                out.unknown += 1;
                continue;
            }
            out.unjudged += 1;
            if matches!(e["decided"].as_str(), Some("deny" | "ask" | "block")) {
                out.would += 1;
            }
        }
        out
    }

    /// Whether nothing was reported.
    pub fn none(self) -> bool {
        self == Counts::default()
    }

    /// `unjudged-write=N would-deny=M` (and `unknown=K`), for a row.
    pub fn text(self) -> String {
        let mut out = format!(
            "unjudged-write={} would-refuse={}",
            self.unjudged, self.would
        );
        if self.unknown > 0 {
            out.push_str(&format!(" unknown={}", self.unknown));
        }
        out
    }
}

/// Flag each rule row of the current session `!unjudged-write`, with
/// both counts; how many of its calls a rule would have refused, in all.
pub fn flag_rows(ws: &Workspace, rows: &mut [crate::emit::Row]) -> usize {
    let (Some(session), Some(path)) = (ws.seat.session.as_deref(), log::path(ws)) else {
        return 0;
    };
    let (entries, _) = log::read(&path);
    let mine: Vec<&Value> = (entries.iter())
        .filter(|e| is_after(e) && e["session"] == session)
        .collect();
    let mut would = 0;
    for row in rows.iter_mut().filter(|r| r.kind == "guard") {
        let c = Counts::of(
            mine.iter()
                .copied()
                .filter(|e| e["rule"] == row.id.as_str()),
        );
        if c.none() {
            continue;
        }
        would += c.would;
        row.flags.push("!unjudged-write".into());
        row.more.push(crate::emit::More {
            label: "unjudged-write",
            text: format!("this session: {}; nothing was refused", c.text()),
            ..crate::emit::More::default()
        });
    }
    would
}

/// The state files left in `trees/<session>/`, each with its age. Only a
/// state is one: a `.json` file, in a folder that is not a work tree. A
/// child's own tree is kept there too, and nothing in it is read or removed.
fn states(ws: &Workspace, now: i64) -> Vec<(std::path::PathBuf, i64)> {
    let Some(repo) = ws.repo.as_ref() else {
        return Vec::new();
    };
    let root = repo.git_dir.join("writfold").join(super::tree::DIR);
    let mut out = Vec::new();
    for session in std::fs::read_dir(root).into_iter().flatten().flatten() {
        let folder = session.path();
        if !session.file_type().is_ok_and(|kind| kind.is_dir())
            || folder.join(".git").symlink_metadata().is_ok()
        {
            continue;
        }
        for file in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            if !file.file_type().is_ok_and(|kind| kind.is_file())
                || file.path().extension().is_none_or(|end| end != "json")
            {
                continue;
            }
            let age = file
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| now - i64::try_from(d.as_secs()).unwrap_or(0));
            out.push((file.path(), age));
        }
    }
    out
}

/// The hooks part of `kb check`: one line per retained session with
/// reports, and one for states nobody reported; each with its exit.
/// States past the retained window are removed here.
pub fn check(ws: &Workspace, now: i64) -> Vec<(String, u8)> {
    let mut out = Vec::new();
    let mut by: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    if let Some(path) = log::path(ws) {
        let (entries, _) = log::read(&path);
        for e in entries.into_iter().filter(is_after) {
            let fresh = (e["at"].as_str().and_then(crate::time::parse))
                .is_some_and(|at| now - at <= RETAINED);
            if fresh {
                by.entry(e["session"].as_str().unwrap_or("").to_owned())
                    .or_default()
                    .push(e);
            }
        }
    }
    for (session, entries) in by {
        let c = Counts::of(entries.iter());
        let code = u8::from(c.would > 0 || c.unknown > 0) * 2;
        out.push((
            format!(
                "session {session}: shell calls wrote files a write rule did not judge: {}; nothing was refused",
                c.text()
            ),
            code,
        ));
    }
    let mut left = 0;
    for (file, age) in states(ws, now) {
        if age > RETAINED {
            // An old state is only a leftover; it is removed.
            #[expect(
                clippy::let_underscore_must_use,
                reason = "a state that stays is reported again"
            )]
            let _ = std::fs::remove_file(file);
        } else if age > ORPHAN {
            left += 1;
        }
    }
    if left > 0 {
        out.push((
            format!(
                "{left} shell calls left a tree state no report removed: their writes are unknown"
            ),
            2,
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_report_counts_once_and_an_unknown_is_not_a_clean_call() {
        let entries = [
            json!({"event": "after", "paths": 2, "decided": "deny"}),
            json!({"event": "after", "paths": 1, "decided": "pass"}),
            json!({"event": "after", "paths": null, "decided": "unknown"}),
            json!({"rule": "r", "decided": "deny"}),
        ];
        let c = Counts::of(entries.iter());
        assert_eq!((c.unjudged, c.would, c.unknown), (2, 1, 1));
        assert!(Counts::of(entries[3..].iter()).none());
        assert_eq!(c.text(), "unjudged-write=2 would-refuse=1 unknown=1");
    }
}
