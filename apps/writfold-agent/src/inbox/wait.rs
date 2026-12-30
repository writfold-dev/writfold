//! `writfold-agent wait ID [--seconds N] [--after ROW] [--kb DIR]` (#1082):
//! follows the session journal (sharing `show::fold::fold_session`), prints
//! transcript rows after `ROW` and one state line. Exit 0 when ended, 9 when
//! still running.
use super::format::{self, Record};
use crate::{
    journal::{self, fate::Outcome},
    show::fold::fold_session,
};
use std::collections::BTreeSet;
use std::io::Write;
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
    let deadline = args
        .seconds
        .map(|s| Instant::now() + Duration::from_secs(s));
    let inbox_path = format::beside_journal(args.journal_path);
    loop {
        let running = journal::is_locked(args.journal_path);
        let read = match journal::view(args.journal_path) {
            Ok(Some(read)) => read,
            Ok(None) => return Err(format!("no such session: {}", args.session)),
            Err(journal::Refused::Damaged(line, why)) => {
                return Err(format!("journal damaged at line {line}: {why}"));
            }
            Err(why) => return Err(why.to_string()),
        };
        let folded = fold_session(&read);
        let lapsed_tail = if running {
            Vec::new()
        } else {
            unaccounted_after_close(&inbox_path, &folded.fates)
        };
        let has_notice_fate = folded.fates.iter().any(|(idx, fate)| {
            *idx >= args.after
                && matches!(
                    fate.outcome,
                    Outcome::Refused | Outcome::Bounced | Outcome::Lapsed
                )
        });
        let timed_out = deadline.is_some_and(|at| Instant::now() >= at);
        if !running || has_notice_fate || timed_out {
            return print_snapshot(&args, &folded, running, &lapsed_tail, out);
        }
        std::thread::sleep(POLL);
    }
}

fn print_snapshot(
    args: &WaitArgs<'_>,
    folded: &crate::show::fold::SessionFold,
    running: bool,
    lapsed_tail: &[String],
    out: &mut impl Write,
) -> Result<u8, String> {
    let start = args.after.min(folded.rows.len());
    for row in &folded.rows[start..] {
        writeln!(out, "{row}").map_err(|why| why.to_string())?;
    }
    let total_rows = folded.rows.len().saturating_add(lapsed_tail.len());
    if args.after < total_rows {
        let tail_start = args.after.saturating_sub(folded.rows.len());
        for id in lapsed_tail.get(tail_start..).unwrap_or(&[]) {
            writeln!(
                out,
                "lapsed: {id}, no sitting took it; next: --resume {} --prompt",
                args.session
            )
            .map_err(|why| why.to_string())?;
        }
    }
    let state = if running {
        "running"
    } else if folded.ended.is_some() {
        ended_word(folded.ended)
    } else {
        "ended"
    };
    let tokens = folded
        .report
        .total
        .input
        .unwrap_or(0)
        .saturating_add(folded.report.total.output.unwrap_or(0));
    writeln!(
        out,
        "# session={} state={state} row={total_rows} requests={} tokens={tokens}",
        args.session, folded.report.total.requests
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
