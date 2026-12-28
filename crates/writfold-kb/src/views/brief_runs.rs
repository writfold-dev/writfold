//! The runs a brief shows (#339): the newest run with its last checkpoint
//! entry, then the other open runs in scope, newest activity first (the
//! order of `runs --open`), at most [`OPEN_LIMIT`]; the rest are counted
//! in a note that names `runs --open`. How many are listed and left out is
//! the proved [`writfold_core::brief`] (`proofs/Writfold/Brief.lean`);
//! querying the runs and the rows are tested
//! (`apps/writfold/tests/kb_brief_self.rs`).
use crate::emit::{More, Row};
use crate::error::Result;
use crate::index::query::{self, Rec};
use crate::runs;
use crate::session::Session;
use crate::verbs::record_row;

/// The open runs a brief lists besides the newest run.
pub const OPEN_LIMIT: usize = 5;

/// The checkpoint section's rows, the date `commits` starts from, and the
/// note counting the open runs left out (none when every one is listed).
/// With `passed`, a run of the seat was not taken (#1582): no run's last
/// entry is shown in its place.
pub fn section(
    session: &Session<'_>,
    scope: Option<&str>,
    passed: bool,
) -> Result<(Vec<Row>, Option<String>, Option<String>)> {
    let (mut rows, since, newest) = match passed && scope.is_none() {
        true => (Vec::new(), None, None),
        false => checkpoint(session, scope)?,
    };
    let open: Vec<(Rec, String)> = runs::all(session)?
        .into_iter()
        .filter(|(rec, _)| Some(rec.id.as_str()) != newest.as_deref())
        .filter(|(rec, _)| scope.is_none_or(|s| rec.project.as_deref() == Some(s)))
        .filter(|(rec, _)| runs::state(session, rec) == "open")
        .collect();
    let listed = writfold_core::brief::listed(open.len(), OPEN_LIMIT);
    let left = writfold_core::brief::left(open.len(), OPEN_LIMIT);
    rows.extend(
        open.iter()
            .take(listed)
            .map(|(rec, _)| open_row(session, rec)),
    );
    let note = (left > 0).then(|| {
        let narrowed = scope.map(|s| format!(" --project {s}")).unwrap_or_default();
        format!(
            "{left} more open run(s) left out of the brief (it lists {OPEN_LIMIT}, newest first); `writfold kb runs --open{narrowed}` lists them all"
        )
    });
    Ok((rows, since, note))
}

/// One open run besides the newest: its task and last checkpoint entry,
/// without the entry's lines (`resume <run>` shows them).
fn open_row(session: &Session<'_>, rec: &Rec) -> Row {
    let mut row = record_row(session, rec);
    row.kind = "run";
    row.status = Some("open".into());
    let (path, entries) = runs::entries(session, rec);
    if let Some(entry) = entries.last() {
        row.text = format!("{} (checkpoint {})", rec.label(), entry.name);
        row.path = Some(path);
        row.line = Some(entry.first);
    }
    if let Some(unread) = runs::unmerged_row(session, rec) {
        row.text = format!("{} ({})", rec.label(), unread.text);
        row.path = unread.path;
        row.flags.extend(unread.flags);
    }
    row
}

/// The newest run's last checkpoint entry, its date (for `commits`) and
/// the run's ID.
fn checkpoint(
    session: &Session<'_>,
    scope: Option<&str>,
) -> Result<(Vec<Row>, Option<String>, Option<String>)> {
    let runs = query::records(
        &session.conn,
        "kind = 'run' AND (?1 IS NULL OR project = ?1) ORDER BY coalesce(created, '') DESC, id DESC LIMIT 1",
        &[&scope],
    )?;
    let Some(run) = runs.into_iter().next() else {
        return Ok((Vec::new(), None, None));
    };
    let (path, entries) = runs::entries(session, &run);
    let mut row = record_row(session, &run);
    let mut since = run.created.clone();
    if let Some(entry) = entries.last() {
        row.text = format!("{} (checkpoint {})", run.label(), entry.name);
        row.path = Some(path.clone());
        row.line = Some(entry.first);
        since = Some(entry.name.clone());
        for (offset, line) in session
            .lines(&path, entry.first + 1, entry.last)
            .iter()
            .enumerate()
        {
            if !line.trim().is_empty() && row.more.len() < 12 {
                let at = entry.first + 1 + u32::try_from(offset).unwrap_or(0);
                row.more.push(More {
                    extra: Vec::new(),
                    status: None,
                    label: "note",
                    text: line.trim().to_owned(),
                    path: Some(path.clone()),
                    line: Some(at),
                    flags: Vec::new(),
                });
            }
        }
    }
    let mut rows = vec![row];
    rows.extend(runs::unmerged_row(session, &run));
    Ok((rows, since, Some(run.id)))
}
