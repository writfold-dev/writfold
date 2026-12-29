//! `writfold kb gate set-aside FILE… --reason TEXT --by WHO [--run ID]`
//! (#240): record that each named filing of the run, which does not read
//! (`[invalid]`), is set aside on the record, and show it so. A filing
//! that reads is judged and is refused here (a failing gate is waived
//! instead); so is a file of another run, an absent file, or anything but
//! a receipt, statement or cover row. Each is re-read and digested under
//! the run's write lock, and every statement is one create-new write.
use super::set_aside::{self, PREFIX, SetAside};
use super::status::{self, Filings};
use crate::emit::Answers as _;
use crate::emit::{More, Output, Row};
use crate::error::{KbError, Result};
use crate::place::Place;
use crate::session::Session;
use crate::workspace::{GitTool, Workspace};
use crate::write::{Op, unique};
use crate::{runs, time};

/// The verb's arguments.
#[derive(Clone, Debug)]
pub struct SetAsideArgs {
    pub files: Vec<String>,
    pub reason: String,
    pub by: String,
    pub run: Option<String>,
}

/// An invalid filing's row, with the set-aside that moves it when one
/// does.
pub(super) fn row(filings: &Filings, mut row: Row) -> Row {
    let path = row.path.clone().unwrap_or_default();
    if let Some(s) = set_aside::standing(&filings.root, &filings.set_asides, &path) {
        row.text = format!("{}; set aside by {}: {}", row.text, s.by, s.reason);
        row.flags.push("set-aside".into());
    }
    row
}

/// The set-aside statements that do not read, and those that are spent
/// (their file changed, or now reads).
pub(super) fn statement_rows(filings: &Filings) -> Vec<Row> {
    let unread = filings.unread_paths();
    let mut out = Vec::new();
    for f in &filings.set_asides {
        let name = f.path.rsplit('/').next().unwrap_or_default();
        match &f.parsed {
            Err(why) => out.push(status::invalid_row("statement", name, &f.path, why)),
            Ok(s) => {
                let live = unread.contains(&s.file.as_str())
                    && set_aside::digest_of(&filings.root, &s.file).as_deref()
                        == Some(s.file_digest.as_str());
                if !live {
                    out.push(Row {
                        kind: "set-aside",
                        id: name.trim_end_matches(".json").to_owned(),
                        status: Some("spent".into()),
                        text: format!(
                            "{} changed or now reads, so this sets nothing aside (by {}: {})",
                            s.file, s.by, s.reason
                        ),
                        path: Some(f.path.clone()),
                        line: Some(1),
                        flags: vec!["spent".into()],
                        section: Some("gates"),
                        more: Vec::<More>::new(),
                        ..Row::default()
                    });
                }
            }
        }
    }
    out
}

/// A named file as a KB-relative path of the run: a path, or a bare name
/// found in its receipts, statements or covers.
fn resolve(root: &std::path::Path, run_dir: &str, file: &str) -> Result<String> {
    let found = match file.contains('/') {
        true => (file.starts_with(&format!("{run_dir}/")) && root.join(file).is_file())
            .then(|| file.to_owned()),
        false => ["gates", "statements", "covers"]
            .iter()
            .map(|d| format!("{run_dir}/{d}/{}", file.trim_end_matches(".json")))
            .map(|p| format!("{p}.json"))
            .find(|p| root.join(p).is_file()),
    };
    found.ok_or_else(|| {
        KbError::Refused(format!(
            "{file} is not a receipt, statement or cover row of this run ({run_dir}/gates, statements or covers)"
        ))
    })
}

/// Why `path` reads invalid now; `Err` when it reads (or is not a filing).
fn why_invalid(filings: &Filings, path: &str) -> Result<String> {
    let found = (filings
        .receipts
        .iter()
        .map(|f| (&f.path, f.parsed.as_ref().err())))
    .chain(
        filings
            .statements
            .iter()
            .map(|f| (&f.path, f.parsed.as_ref().err())),
    )
    .chain(
        filings
            .covers
            .iter()
            .map(|f| (&f.path, f.parsed.as_ref().err())),
    )
    .find(|(p, _)| p.as_str() == path);
    match found {
        Some((_, Some(why))) => Ok(why.clone()),
        Some((_, None)) => Err(KbError::Refused(format!(
            "{path} reads; a filing that reads is judged. To set a failing gate aside: writfold kb gate waive <gate> --reason TEXT --by WHO"
        ))),
        None => Err(KbError::Refused(format!(
            "{path} is not a filing of this run"
        ))),
    }
}

/// Record one set-aside statement per named file.
pub(super) fn record(
    ws: &Workspace,
    tool: &GitTool,
    request: &Place,
    probe: crate::write::Probe,
    a: &SetAsideArgs,
    now: i64,
) -> Result<Output> {
    let reason = super::statement::check_text("--reason", &a.reason)?;
    let by = super::statement::check_text("--by", &a.by)?;
    if a.files.is_empty() {
        return Err(KbError::Usage(
            "gate set-aside needs one or more FILE".into(),
        ));
    }
    let session = Session::open(ws, Some(tool), false, now)?;
    let rec = super::target(&session, a.run.as_deref())?;
    let run_dir = runs::dir(&rec);
    let filings = Filings::read(&ws.root, &run_dir, &rec.id);
    let mut ops = Vec::new();
    let mut written = Vec::new();
    let last = (filings
        .set_asides
        .iter()
        .filter_map(|f| f.parsed.as_ref().ok()))
    .map(|s| s.seq)
    .max()
    .unwrap_or(0);
    for (n, file) in a.files.iter().enumerate() {
        let path = resolve(&ws.root, &run_dir, file)?;
        let was = why_invalid(&filings, &path)?;
        let digest = set_aside::digest_of(&ws.root, &path)
            .ok_or_else(|| KbError::Refused(format!("{path} cannot be read")))?;
        let seq = last + n as u64 + 1;
        let s = SetAside {
            run: rec.id.clone(),
            file: path.clone(),
            file_digest: digest,
            was,
            reason: reason.clone(),
            by: by.clone(),
            recorded: time::stamp(now),
            seq,
            author: Some(crate::author::Stamp::for_workspace(ws)),
        };
        let out = format!(
            "{run_dir}/{}/{PREFIX}{}.json",
            super::statement::DIR,
            unique(now, &path)
        );
        ops.push(Op::Create {
            path: out.clone(),
            bytes: set_aside::bytes(&s),
        });
        written.push((out, path));
    }
    let state = (ws.repo.as_ref())
        .map(|r| r.git_dir.join("writfold"))
        .ok_or_else(|| KbError::Refused("gates need a KB under Git".into()))?;
    crate::write::apply(ws, &state, "gate set-aside", &ops, probe)?;
    let mut answer = crate::emit::Answer::default();
    for (out, path) in &written {
        answer.notes.push(format!(
            "recorded {out}: {path} is set aside (by {by}: {reason})"
        ));
    }
    answer
        .notes
        .push("written to the KB work tree; commit it to share it".into());
    answer.counts.push(("set_aside", written.len()));
    let frame = super::frame(request, "gate-set-aside", vec![rec.id.clone()]);
    session.emit(&answer, &frame)
}
