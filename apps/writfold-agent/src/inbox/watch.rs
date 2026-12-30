//! Background inbox watcher and crash recovery helpers for driven sittings
//! (#1082).
use super::format::{self, RawLine, Record};
use super::sitting::admit_line;
use crate::journal::{
    self, Line,
    fate::{Fate, Outcome},
    log::Log,
};
use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{
    Arc, Mutex, PoisonError,
    atomic::{AtomicBool, Ordering},
    mpsc::Sender as MpscSender,
};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use writfold_harness::{bus::Sender, event::Event};

/// Poll interval for the inbox watcher thread.
const POLL: Duration = Duration::from_millis(20);

pub(super) enum Wake {
    Line(RawLine),
    Driver,
    TimedOut,
}

pub(super) fn prior_ids(read: Option<&journal::Read>) -> (BTreeSet<String>, BTreeSet<String>) {
    let mut taken = BTreeSet::new();
    let mut fated = BTreeSet::new();
    let Some(read) = read else {
        return (taken, fated);
    };
    for row in &read.rows {
        match row {
            Line::Applied(Event::OperatorMail {
                from: Sender::Program,
                id: Some(id),
                ..
            }) => {
                taken.insert(id.clone());
            }
            Line::Fate(fate) if fate.outcome != Outcome::Skipped => {
                fated.insert(fate.id.clone());
            }
            _ => {}
        }
    }
    (taken, fated)
}

pub(super) fn next_sitting_number(path: &Path) -> io::Result<u64> {
    let mut max = 0u64;
    for (_, raw) in format::scan_all(path)? {
        if let Ok(Record::Opened { sitting }) = raw.parsed {
            max = max.max(sitting);
        }
    }
    Ok(max.saturating_add(1))
}

pub(super) fn recover_before_open(
    path: &Path,
    sitting: u64,
    own: bool,
    (taken_ids, fated_ids, seen): (
        &BTreeSet<String>,
        &mut BTreeSet<String>,
        &mut BTreeSet<String>,
    ),
    log: &Log,
) -> io::Result<(u64, usize)> {
    let mut start_offset = 0u64;
    let mut start_line = 0usize;
    for (end_offset, raw) in format::scan_all(path)? {
        if matches!(
            raw.parsed,
            Ok(Record::Opened { sitting: s }) if s == sitting
        ) {
            start_offset = end_offset;
            start_line = raw.number;
            break;
        }
        if let Ok(Record::Mail { id, .. }) = raw.parsed {
            let _ = admit_line(true, own, false, seen.contains(&id));
            if !fated_ids.contains(&id) {
                let (outcome, reason) = if taken_ids.contains(&id) {
                    (
                        Outcome::Bounced,
                        "the sitting died after taking the message".to_owned(),
                    )
                } else {
                    (
                        Outcome::Lapsed,
                        "the sitting died before taking the message".to_owned(),
                    )
                };
                log.fate(&Fate {
                    id: id.clone(),
                    outcome,
                    reason: Some(reason),
                })
                .map_err(io::Error::other)?;
                fated_ids.insert(id.clone());
                seen.insert(id);
            }
        }
    }
    for id in taken_ids {
        if !fated_ids.contains(id) {
            log.fate(&Fate {
                id: id.clone(),
                outcome: Outcome::Bounced,
                reason: Some("the sitting died after taking the message".to_owned()),
            })
            .map_err(io::Error::other)?;
            fated_ids.insert(id.clone());
            seen.insert(id.clone());
        }
    }
    Ok((start_offset, start_line))
}

pub(super) fn spawn_watcher(
    path: PathBuf,
    cursor: Arc<Mutex<(u64, usize)>>,
    stop: Arc<AtomicBool>,
    tx: MpscSender<Wake>,
    deadline: Option<Instant>,
) -> io::Result<JoinHandle<()>> {
    std::thread::Builder::new()
        .name("inbox-watch".to_owned())
        .spawn(move || {
            let mut sent_timeout = false;
            while !stop.load(Ordering::SeqCst) {
                let (mut offset, mut line_no) =
                    *cursor.lock().unwrap_or_else(PoisonError::into_inner);
                if let Ok(lines) = format::read_from(&path, &mut offset, &mut line_no) {
                    *cursor.lock().unwrap_or_else(PoisonError::into_inner) = (offset, line_no);
                    for line in lines {
                        if tx.send(Wake::Line(line)).is_err() {
                            return;
                        }
                    }
                }
                if !sent_timeout
                    && let Some(at) = deadline
                    && Instant::now() >= at
                {
                    sent_timeout = true;
                    let _ = tx.send(Wake::TimedOut);
                }
                std::thread::sleep(POLL);
            }
        })
}
