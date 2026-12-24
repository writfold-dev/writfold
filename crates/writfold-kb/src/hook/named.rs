//! Session start's "named here" part (#26): records that the session's
//! surroundings already name, looked up before the first prompt. The names
//! are the ticket-shaped words of the working repository's branch and of
//! the current run's task, and the repository's own directory name. Each
//! is looked up in the `exact` tier only ([`query::resolve`]: an ID, a
//! ticket, a typed ID, an alias or an asset locator), so a name that is not
//! a record adds nothing and no ranking is involved. Reads the HEAD file
//! and the derived index (which `brief` has just refreshed); spawns
//! nothing.
//!
//! When the working directory names a project (as `brief` infers it), the
//! part says so with the `find --context project=P` that orders later
//! lookups, an ambiguous name lists that project's records first
//! ([`writfold_core::find::context_order`]), and each row carries at most
//! [`NEIGHBOURS`] `linked:` lines ([`writfold_core::find::neighbours`]) (#25).
use crate::error::{KbError, Result};
use crate::index::query::{self, Rec, Resolved};
use crate::parse::ticket;
use crate::workspace::Workspace;
use std::path::Path;

/// At most this many names are looked up, and this many rows shown.
const MAX_NAMES: usize = 6;
const MAX_ROWS: usize = 5;
/// At most this many neighbour lines under each row.
pub const NEIGHBOURS: usize = 3;

/// The ticket-shaped words of `text`: `feature/hbr-101-flush` gives
/// `HBR-101`; `HBR101` and `hbr 101` too.
pub fn tickets(text: &str) -> Vec<String> {
    let words: Vec<&str> = text
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let mut found = Vec::new();
    for (i, word) in words.iter().enumerate() {
        let next = words.get(i.saturating_add(1)).copied().unwrap_or_default();
        let pair = (word.bytes().all(|b| b.is_ascii_alphabetic())
            && !next.is_empty()
            && next.bytes().all(|b| b.is_ascii_digit()))
        .then(|| ticket(&format!("{word}-{next}")))
        .flatten();
        for t in pair.into_iter().chain(ticket(word)) {
            if !found.contains(&t) {
                found.push(t);
            }
        }
    }
    found
}

/// The branch the working repository's HEAD names, without `refs/heads/`.
fn branch(top: &Path) -> Option<String> {
    let dot = top.join(".git");
    let git_dir = if dot.is_file() {
        let text = std::fs::read_to_string(&dot).ok()?;
        top.join(text.strip_prefix("gitdir:")?.trim())
    } else {
        dot
    };
    let head = std::fs::read_to_string(git_dir.join("HEAD")).ok()?;
    let name = head.strip_prefix("ref: refs/heads/")?.trim();
    Some(name.to_owned())
}

/// The names to look up, each with where it came from.
fn names(ws: &Workspace, cwd: &Path, task: Option<&str>) -> Vec<(String, String)> {
    let mut names: Vec<(String, String)> = Vec::new();
    let top = cwd.ancestors().find(|d| d.join(".git").exists());
    if let Some(name) = top.and_then(branch) {
        for t in tickets(&name) {
            names.push((t, format!("branch {name}")));
        }
    }
    if let Some(task) = task {
        for t in tickets(task) {
            names.push((t, "the run's task".into()));
        }
    }
    let repo_name = top
        .filter(|t| std::fs::canonicalize(t).ok() != std::fs::canonicalize(&ws.root).ok())
        .and_then(|t| t.file_name())
        .map(|n| n.to_string_lossy().into_owned());
    if let Some(name) = repo_name {
        names.push((name, "the repository's name".into()));
    }
    let mut seen = Vec::new();
    names.retain(|(n, _)| {
        let new = !seen.contains(n);
        seen.push(n.clone());
        new
    });
    names.truncate(MAX_NAMES);
    names
}

fn row(rec: &Rec, from: &str) -> String {
    let status = rec
        .status
        .as_deref()
        .map(|s| format!(" [{s}]"))
        .unwrap_or_default();
    let title = rec.title.as_deref().unwrap_or_default();
    format!(
        "{} {}{status} {title} @{}:{} (named by {from})\n",
        rec.kind, rec.id, rec.path, rec.line
    )
}

/// Whether `rec` belongs to `project`: its field, or a path under it.
fn home(rec: &Rec, project: &str) -> bool {
    rec.project.as_deref() == Some(project) || rec.path.starts_with(&format!("{project}/"))
}

/// A row's neighbour lines: edges out then in, in key order, `+N more`.
fn linked(conn: &rusqlite::Connection, id: &str) -> Result<String> {
    let total = query::edge_count(conn, id)?;
    let lines = writfold_core::find::neighbours(true, total, NEIGHBOURS);
    let mut edges = query::edges_within(conn, id, true, lines.shown)?.0;
    let room = lines.shown.saturating_sub(edges.len());
    edges.extend(query::edges_within(conn, id, false, room)?.0);
    let mut out = String::new();
    for e in edges {
        let (arrow, other) = if e.src == id {
            ("", &e.dst)
        } else {
            ("← ", &e.src)
        };
        out.push_str(&format!(
            "  linked: {arrow}{} {other} @{}:{}\n",
            e.rel, e.path, e.line
        ));
    }
    if lines.more > 0 {
        out.push_str(&format!(
            "  linked: +{} more (writfold kb context {id})\n",
            lines.more
        ));
    }
    Ok(out)
}

/// The part, or `None` when no name is a record and no project is named
/// here (or there is no index). An index that is busy or cannot be read is
/// one line saying the names were not looked up.
pub fn block(ws: &Workspace, cwd: &Path, run: Option<&str>) -> Option<String> {
    let file = crate::index::index_file(ws.repo.as_ref()?).ok()?;
    if !file.is_file() {
        return None;
    }
    crate::index::busy::peek(&file)
        .map_err(KbError::from)
        .and_then(|conn| found(ws, &conn, cwd, run))
        .unwrap_or_else(|error| {
            Some(format!(
                "\nNamed here: not looked up, {}: `writfold kb find NAME` to look\n",
                crate::index::busy::why(&error)
            ))
        })
}

fn found(
    ws: &Workspace,
    conn: &rusqlite::Connection,
    cwd: &Path,
    run: Option<&str>,
) -> Result<Option<String>> {
    let task = match run {
        Some(run) => query::record(conn, run)?.and_then(|rec| rec.title),
        None => None,
    };
    let project = match crate::verbs::home::infer_in(ws, conn, ws.repo.is_some(), cwd) {
        Ok(inferred) => inferred.project(),
        Err(busy @ KbError::Busy(_)) => return Err(busy),
        // The place names no project; the names are still looked up.
        Err(_) => None,
    };
    let mut rows: Vec<String> = Vec::new();
    for (name, from) in names(ws, cwd, task.as_deref()) {
        let found = match query::resolve(conn, &name)? {
            Resolved::One(rec) => vec![*rec],
            Resolved::Many(recs) => recs,
            Resolved::None => Vec::new(),
        };
        let inside: Vec<bool> = (found.iter())
            .map(|rec| project.as_deref().is_some_and(|p| home(rec, p)))
            .collect();
        let order = writfold_core::find::context_order(project.is_some(), &inside);
        for rec in order.into_iter().filter_map(|at| found.get(at)) {
            let line = row(rec, &from);
            if !rows.iter().any(|r| r.starts_with(&line)) && rows.len() < MAX_ROWS {
                rows.push(format!("{line}{}", linked(conn, &rec.id)?));
            }
        }
    }
    let here = project.map(|p| {
        format!("Project here: {p} (`writfold kb find --context project={p} TEXT` lists its names first)\n")
    });
    if rows.is_empty() {
        return Ok(here.map(|h| format!("\n{h}")));
    }
    Ok(Some(format!(
        "\nNamed here (exact matches for the branch, the run's task and the repository; `writfold kb find NAME` for more):\n{}{}",
        rows.concat(),
        here.unwrap_or_default()
    )))
}

#[cfg(test)]
mod tests {
    use super::tickets;

    #[test]
    fn ticket_shaped_words() {
        assert_eq!(tickets("feature/hbr-101-flush"), ["HBR-101"]);
        assert_eq!(tickets("HBR101 and lan 20"), ["HBR-101", "LAN-20"]);
        assert!(tickets("main").is_empty());
        // Only a candidate: looked up exactly, a miss adds nothing.
        assert_eq!(tickets("release-2026"), ["RELEASE-2026"]);
    }
}
