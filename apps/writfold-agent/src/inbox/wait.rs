//! `writfold-agent wait ID [--seconds N] [--after ROW] [--kb DIR]` (#1082, #1406):
//! follows the session journal through `journal::stream::StreamReader` (sharing
//! `show::fold::SessionFolder` with `show`), prints transcript rows after `ROW`
//! and one state line. Exit 0 when ended, 9 when still running.
use super::format::{self, Record};
use crate::{
    journal::{self, Refused, fate::Outcome, stream::StreamReader},
    show::folder::SessionFolder,
};
use std::collections::BTreeSet;
use std::io::Write;
use std::ops::ControlFlow;
use std::path::Path;
use std::time::{Duration, Instant};
use writfold_harness::engine::ended_word;

const POLL: Duration = Duration::from_millis(25);

/// Options for `wait`.
pub struct WaitArgs<'a> {
    pub session: &'a str,
    pub journal_path: &'a Path,
    pub seconds: Option<u64>,
    pub after: usize,
}

/// Run `wait` writing output to `out`. Returns exit code: 0 ended, 9 running.
pub fn run(args: WaitArgs<'_>, out: &mut impl Write) -> Result<u8, String> {
    if !args.journal_path.exists() {
        return Err(format!("no such session: {}", args.session));
    }
    let map_err = |why: Refused| match why {
        Refused::Damaged(line, why) => format!("journal damaged at line {line}: {why}"),
        other => other.to_string(),
    };
    let mut reader = StreamReader::open(args.journal_path).map_err(map_err)?;
    let mut folder = SessionFolder::new();
    let deadline = args
        .seconds
        .map(|s| Instant::now() + Duration::from_secs(s));
    let inbox_path = format::beside_journal(args.journal_path);
    let mut running = journal::is_locked(args.journal_path);
    reader
        .follow(POLL, |step| {
            if let Some(item) = step {
                folder.push(&item);
                return ControlFlow::Continue(());
            }
            running = journal::is_locked(args.journal_path);
            let has_notice_fate = folder.fates().iter().any(|(idx, fate)| {
                *idx >= args.after
                    && matches!(
                        fate.outcome,
                        Outcome::Refused | Outcome::Bounced | Outcome::Lapsed
                    )
            });
            let timed_out = deadline.is_some_and(|at| Instant::now() >= at);
            if !running || has_notice_fate || timed_out {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        })
        .map_err(map_err)?;
    if !running {
        for item in reader.poll().map_err(map_err)? {
            folder.push(&item);
        }
    }
    let lapsed_tail = if running {
        Vec::new()
    } else {
        unaccounted_after_close(&inbox_path, folder.fates())
    };
    print_snapshot(&args, &folder, running, &lapsed_tail, out)
}

fn print_snapshot(
    args: &WaitArgs<'_>,
    folder: &SessionFolder,
    running: bool,
    lapsed_tail: &[String],
    out: &mut impl Write,
) -> Result<u8, String> {
    let rows = folder.rows();
    let start = args.after.min(rows.len());
    for row in &rows[start..] {
        writeln!(out, "{row}").map_err(|why| why.to_string())?;
    }
    let total_rows = rows.len().saturating_add(lapsed_tail.len());
    if args.after < total_rows {
        let tail_start = args.after.saturating_sub(rows.len());
        for id in lapsed_tail.get(tail_start..).unwrap_or(&[]) {
            writeln!(
                out,
                "lapsed: {id}, no sitting took it; next: --resume {} --prompt",
                args.session
            )
            .map_err(|why| why.to_string())?;
        }
    }
    let ended = folder.ended();
    let state = if running {
        "running"
    } else if ended.is_some() {
        ended_word(ended)
    } else {
        "ended"
    };
    writeln!(
        out,
        "# session={} state={state} row={total_rows} requests={} tokens={}",
        args.session,
        folder.total_requests(),
        folder.total_tokens()
    )
    .map_err(|why| why.to_string())?;
    Ok(if running { 9 } else { 0 })
}

/// Message IDs present in the inbox after the last `closed` (or when no sitting
/// runs) that have no `fate` line in the journal yet.
fn unaccounted_after_close(
    inbox_path: &Path,
    fates: &[(usize, crate::journal::fate::Fate)],
) -> Vec<String> {
    let Ok(records) = format::scan_all(inbox_path) else {
        return Vec::new();
    };
    let fated: BTreeSet<&str> = fates.iter().map(|(_, f)| f.id.as_str()).collect();
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for (_, raw) in records {
        if let Ok(Record::Mail { id, .. }) = raw.parsed
            && !fated.contains(id.as_str())
            && seen.insert(id.clone())
        {
            out.push(id);
        }
    }
    out
}

/// Whether `msg_id` was already appended to the inbox or recorded in the
/// journal (#1406 idempotent external append).
pub(super) fn already_recorded(journal_path: &Path, inbox_path: &Path, msg_id: &str) -> bool {
    if let Ok(Some(read)) = journal::view(journal_path)
        && read.rows.iter().any(|row| match row {
            journal::Line::Fate(fate) => fate.id == msg_id,
            journal::Line::Applied(writfold_harness::event::Event::OperatorMail {
                from: writfold_harness::bus::Sender::Program,
                id: Some(id),
                ..
            }) => id == msg_id,
            _ => false,
        })
    {
        return true;
    }
    let Ok(records) = format::scan_all(inbox_path) else {
        return false;
    };
    records
        .into_iter()
        .any(|(_, raw)| matches!(raw.parsed, Ok(Record::Mail { id, .. }) if id == msg_id))
}
