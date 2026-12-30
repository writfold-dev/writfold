//! `writfold kb migrate [--dry-run]` (#1783): one idempotent command for an
//! existing KB.
//!
//! - Writes `.writfold/kb.toml` after showing what it will say: in a repository
//!   of the KB's own `commit = "each-write"`, `proposals = "tracked"`,
//!   `push = "never"`; in a repository that holds code `commit = "none"`.
//! - Moves each run's `"worktree"` path out of tracked `writfold-run.json` into
//!   the local binding `<git dir>/writfold/worktrees/<run-id>`.
//! - Replaces the `.writfold/proposals/.tracked` marker with
//!   `proposals = "tracked"` in `.writfold/kb.toml`.
//! - Rewrites no checkpoint entry, no receipt, no plan event, and no run state.
use crate::emit::Answers as _;
use crate::emit::{Answer, Frame, More, Output, Row};
use crate::error::{KbError, Result};
use crate::place::Place;
use crate::runs::{self, SIDECAR};
use crate::session::Session;
use crate::workspace::{GitTool, Workspace};
use crate::write::{Op, Probe, atomic::digest, commit};
use serde_json::{Map, Value};

const TRACKED_MARKER: &str = ".writfold/proposals/.tracked";

const OWN_KB_TOML: &str = "schema = \"writfold-kb/1\"\ncommit = \"each-write\"\nproposals = \"tracked\"\npush = \"never\"\n";
const CODE_KB_TOML: &str = "schema = \"writfold-kb/1\"\ncommit = \"none\"\n";
const CODE_KB_TOML_TRACKED: &str =
    "schema = \"writfold-kb/1\"\ncommit = \"none\"\nproposals = \"tracked\"\n";

const CODE_NAMES: [&str; 14] = [
    "Cargo.toml",
    "package.json",
    "pyproject.toml",
    "setup.py",
    "go.mod",
    "pom.xml",
    "build.gradle",
    "CMakeLists.txt",
    "Makefile",
    "src",
    "crates",
    "apps",
    "cmd",
    "pkg",
];

const CODE_EXTS: [&str; 8] = ["rs", "py", "js", "ts", "tsx", "go", "c", "h"];

/// Planned changes for `kb migrate`.
struct Plan {
    ops: Vec<Op>,
    worktrees: Vec<(String, String)>,
    rows: Vec<Row>,
}

/// Whether `ws` lives in a repository that holds only the KB (not code).
pub fn is_kb_own_repo(ws: &Workspace) -> bool {
    let Some(repo) = &ws.repo else {
        return false;
    };
    if !repo.prefix.is_empty() {
        return false;
    }
    let Ok(entries) = std::fs::read_dir(&ws.root) else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if CODE_NAMES.contains(&name) {
            return false;
        }
        if entry.path().is_file()
            && let Some((_, ext)) = name.rsplit_once('.')
            && CODE_EXTS.contains(&ext)
        {
            return false;
        }
    }
    true
}

/// Build the migration plan without touching disk.
fn plan(session: &Session<'_>) -> Result<Plan> {
    let ws = session.ws;
    let mut ops = Vec::new();
    let mut worktrees = Vec::new();
    let mut rows = Vec::new();
    let has_marker = ws.root.join(TRACKED_MARKER).is_file();
    plan_setting(ws, has_marker, &mut ops, &mut rows)?;
    plan_worktrees(ws, &mut ops, &mut worktrees, &mut rows)?;
    plan_keeping(session, &mut ops, &mut rows)?;
    crate::vocab::fmt_cmd::plan_migrate(ws, &mut ops, &mut rows)?;
    if has_marker {
        let old = crate::files::whole(ws.root.join(TRACKED_MARKER))?;
        ops.push(Op::Remove {
            path: TRACKED_MARKER.to_owned(),
            expected: digest(&old),
        });
        rows.push(Row {
            kind: "migrate",
            id: TRACKED_MARKER.to_owned(),
            status: Some("remove".into()),
            text: "replaced by proposals = \"tracked\" in .writfold/kb.toml".into(),
            path: Some(TRACKED_MARKER.to_owned()),
            ..Row::default()
        });
    }
    Ok(Plan {
        ops,
        worktrees,
        rows,
    })
}

fn plan_setting(
    ws: &Workspace,
    has_marker: bool,
    ops: &mut Vec<Op>,
    rows: &mut Vec<Row>,
) -> Result<()> {
    let path = commit::SETTING;
    let file = ws.root.join(path);
    if !file.exists() {
        let text = match (is_kb_own_repo(ws), has_marker) {
            (true, _) => OWN_KB_TOML,
            (false, true) => CODE_KB_TOML_TRACKED,
            (false, false) => CODE_KB_TOML,
        };
        ops.push(Op::Create {
            path: path.to_owned(),
            bytes: text.as_bytes().to_vec(),
        });
        rows.push(setting_row("create", path, text));
        return Ok(());
    }
    if has_marker && !commit::proposals_tracked_at(&ws.root) {
        let old = crate::files::whole(&file)?;
        let text = String::from_utf8(old.clone())
            .map_err(|_| KbError::Refused(format!("{path} is not valid UTF-8")))?;
        let updated = with_tracked_proposals(&text);
        ops.push(Op::Replace {
            path: path.to_owned(),
            expected: digest(&old),
            bytes: updated.as_bytes().to_vec(),
        });
        rows.push(setting_row("update", path, &updated));
    }
    Ok(())
}

fn setting_row(status: &str, path: &str, text: &str) -> Row {
    let mut row = Row {
        kind: "migrate",
        id: path.to_owned(),
        status: Some(status.to_owned()),
        text: "KB setting".into(),
        path: Some(path.to_owned()),
        ..Row::default()
    };
    for line in text.lines() {
        row.more.push(More {
            label: "line",
            text: line.to_owned(),
            ..More::default()
        });
    }
    row
}

/// Add or switch `proposals = "tracked"` in an existing `.writfold/kb.toml`.
fn with_tracked_proposals(text: &str) -> String {
    let mut replaced = false;
    let mut out = String::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("proposals")
            && trimmed
                .strip_prefix("proposals")
                .is_some_and(|r| r.trim_start().starts_with('='))
        {
            out.push_str("proposals = \"tracked\"\n");
            replaced = true;
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    if !replaced {
        out.push_str("proposals = \"tracked\"\n");
    }
    out
}

fn plan_worktrees(
    ws: &Workspace,
    ops: &mut Vec<Op>,
    worktrees: &mut Vec<(String, String)>,
    rows: &mut Vec<Row>,
) -> Result<()> {
    let Ok(dirs) = runs::list_dirs(&ws.root) else {
        return Ok(());
    };
    for (run_id, run_dir) in dirs {
        let rel = format!("{run_dir}/{SIDECAR}");
        let Ok(old) = crate::files::whole(ws.root.join(&rel)) else {
            continue;
        };
        let Ok(Value::Object(map)) = serde_json::from_slice::<Value>(&old) else {
            continue;
        };
        let Some(wt) = map.get("worktree").and_then(Value::as_str) else {
            continue;
        };
        let wt = wt.to_owned();
        let new_bytes = format_without_worktree(&map)?;
        worktrees.push((run_id, wt));
        ops.push(Op::Replace {
            path: rel.clone(),
            expected: digest(&old),
            bytes: new_bytes,
        });
        rows.push(Row {
            kind: "migrate",
            id: rel.clone(),
            status: Some("update".into()),
            text: "move worktree path to local binding".into(),
            path: Some(rel),
            ..Row::default()
        });
    }
    Ok(())
}

/// Create `.writfold/kept-acceptances.json` once for accepted decisions that
/// predate recorded authorship (#1847). Never replaces an existing keeping.
fn plan_keeping(session: &Session<'_>, ops: &mut Vec<Op>, rows: &mut Vec<Row>) -> Result<()> {
    let path = crate::author::keeping::PATH;
    if session.ws.root.join(path).exists() {
        return Ok(());
    }
    let keeping = crate::author::keeping::build(session)?;
    if keeping.entries.is_empty() {
        return Ok(());
    }
    let count = keeping.entries.len();
    ops.push(Op::Create {
        path: path.to_owned(),
        bytes: keeping.to_bytes(),
    });
    rows.push(Row {
        kind: "migrate",
        id: path.to_owned(),
        status: Some("create".into()),
        text: format!("keep {count} accepted decision(s) from before authorship was recorded"),
        path: Some(path.to_owned()),
        ..Row::default()
    });
    Ok(())
}

/// Format a sidecar JSON object without its `"worktree"` key, preserving the
/// standard field order and all remaining values verbatim.
fn format_without_worktree(map: &Map<String, Value>) -> Result<Vec<u8>> {
    const FIRST: [&str; 7] = ["schema", "run_id", "state", "key", "repo", "branch", "base"];
    let mut keys: Vec<&str> = Vec::new();
    for key in FIRST {
        if map.contains_key(key) {
            keys.push(key);
        }
    }
    let mut rest: Vec<&str> = map
        .keys()
        .map(String::as_str)
        .filter(|k| *k != "worktree" && !FIRST.contains(k))
        .collect();
    rest.sort_unstable();
    keys.extend(rest);
    let mut out = String::from("{\n");
    for (i, key) in keys.iter().enumerate() {
        let k = serde_json::to_string(key)
            .map_err(|e| KbError::Refused(format!("sidecar key: {e}")))?;
        let v = serde_json::to_string(&map[*key])
            .map_err(|e| KbError::Refused(format!("sidecar value: {e}")))?;
        let comma = if i + 1 < keys.len() { "," } else { "" };
        out.push_str(&format!("  {k}: {v}{comma}\n"));
    }
    out.push_str("}\n");
    Ok(out.into_bytes())
}

/// Execute `writfold kb migrate [--dry-run]`.
pub fn execute(
    ws: &Workspace,
    request: &Place,
    probe: Probe,
    dry_run: bool,
    now: i64,
) -> Result<Output> {
    let Some(repo) = &ws.repo else {
        return Err(KbError::Refused(
            "migrate needs a KB under Git (local worktree bindings live in its Git directory)"
                .into(),
        ));
    };
    let tool = GitTool::locate()?;
    let session = Session::open(ws, Some(&tool), false, now)?;
    let planned = plan(&session)?;
    let mut answer = Answer {
        rows: planned.rows,
        counts: vec![("changes", planned.ops.len())],
        ..Answer::default()
    };
    if planned.ops.is_empty() {
        answer
            .notes
            .push("already migrated: nothing to change".into());
    } else if dry_run {
        answer.notes.push("dry run: nothing was written".into());
    } else {
        let state = repo.git_dir.join("writfold");
        for (run_id, wt) in &planned.worktrees {
            crate::workspace::seat::set_run_worktree(&state, run_id, wt)?;
        }
        commit::apply_migrating(ws, &state, "migrate", &planned.ops, probe)?;
        let paths = planned.ops.iter().filter_map(Op::path).map(str::to_owned);
        ws.trace().written.extend(paths);
        if ws.trace().commits.is_empty() {
            answer
                .notes
                .push("written to the work tree; commit it to share it".into());
        }
        answer.notes.push(
            "existing checkpoint.md, done files and run states were left untouched; all readers \
             read both old and new forms"
                .into(),
        );
    }
    let session = Session::open(ws, Some(&tool), false, now)?;
    let args = if dry_run {
        vec!["--dry-run".into()]
    } else {
        Vec::new()
    };
    let frame = Frame {
        verb: "migrate".into(),
        args,
        budget: request.budget,
        cursor: request.cursor.clone(),
        json: request.json,
    };
    session.emit(&answer, &frame)
}
