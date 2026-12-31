//! Reading and judging a journal file on disk (#470, #1406, #920, #1514).
use super::decode::{self, DecodeError, Line, LineMeta, ParsedLine};
use super::log::Locked;
use super::{Refused, Stood, is_gate_run, setup, stamp};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{File, TryLockError};
use std::io::{ErrorKind, Read as _};
use std::path::Path;
use writfold_core::native::session::{Opening, opening};
use writfold_harness::{event::Event, id::CallId, tool::ResultClass};

/// A journal read back.
#[derive(Debug, Default)]
pub struct Read {
    pub unnumbered: BTreeSet<usize>,
    pub events: Vec<Event>,
    pub intents: Vec<(CallId, String, String)>,
    pub reconciled: Vec<(CallId, String)>,
    pub abandoned: Vec<CallId>,
    pub cleared: Vec<CallId>,
    pub rows: Vec<Line>,
    pub builds: Vec<Option<stamp::Build>>,
    pub torn: bool,
    pub contract: Option<u64>,
    pub skipped_unknown: usize,
    pub last_seq: Option<u64>,
    pub seq_gaps: Vec<(u64, u64)>,
    pub stamps: Vec<LineMeta>,
    pub classes: BTreeMap<CallId, ResultClass>,
    pub picture_sent: Vec<super::picture::PictureSent>,
    pub picture_settled: Vec<super::picture::PictureSettled>,
    pub picture_left: Vec<super::picture::PictureLeft>,
    pub text_withheld: Vec<super::withhold::TextWithheld>,
    pub compose_looks: Vec<super::compose::ComposeLookLine>,
}

pub(super) fn judged(bytes: &[u8], held: bool) -> Result<(Read, usize), Refused> {
    let whole = (bytes.iter())
        .rposition(|byte| *byte == b'\n')
        .map_or(0, |last| last.saturating_add(1));
    let (ended, tail) = bytes.split_at(whole);
    let mut chunks = BTreeMap::new();
    let mut rows: Vec<Result<ParsedLine, DecodeError>> = Vec::new();
    for raw in ended.split_inclusive(|byte| *byte == b'\n') {
        let decoded = match std::str::from_utf8(raw) {
            Ok(text) => decode::line_with_chunks(text.trim_end_matches('\n'), &mut chunks),
            Err(why) => Err(DecodeError::Damaged(why.to_string())),
        };
        if let Ok(parsed) = &decoded
            && let Line::Applied(Event::ToolOutput { call, chunk }) = &parsed.line
        {
            chunks.entry(*call).or_default().push_str(chunk);
        }
        rows.push(decoded);
    }
    let parsed_flags: Vec<bool> = rows.iter().map(Result::is_ok).collect();
    let torn = match opening(&parsed_flags, !tail.is_empty(), held) {
        Opening::Open => false,
        Opening::Torn => true,
        Opening::Held => return Err(Refused::Held),
        Opening::Damaged(at) => match rows.into_iter().nth(at) {
            Some(Err(DecodeError::MustUnderstand { kind, required })) => {
                return Err(Refused::RequiresContract {
                    line: at.saturating_add(1),
                    required,
                    kind,
                });
            }
            Some(Err(DecodeError::Damaged(why))) => {
                return Err(Refused::Damaged(at.saturating_add(1), why));
            }
            _ => return Err(Refused::Damaged(at.saturating_add(1), String::new())),
        },
    };
    let builds = (ended.split_inclusive(|byte| *byte == b'\n'))
        .filter_map(stamp::on_line)
        .collect();
    let mut read = Read {
        torn,
        builds,
        unnumbered: setup::unnumbered(ended),
        ..Read::default()
    };
    for parsed in rows.into_iter().flatten() {
        record_parsed(&mut read, parsed);
    }
    Ok((read, whole))
}

fn record_parsed(read: &mut Read, parsed: ParsedLine) {
    let ParsedLine { line, meta } = parsed;
    if let Some(c) = meta.contract {
        read.contract = Some(c);
    }
    if let Some(seq) = meta.seq {
        if let Some(prev) = read.last_seq {
            let expected = prev.saturating_add(1);
            if seq != expected {
                read.seq_gaps.push((expected, seq));
            }
        }
        read.last_seq = Some(seq);
    }
    match &line {
        Line::Applied(event) => {
            if let Event::ToolReturned { call, .. } = event
                && let Some(class) = meta.class
            {
                read.classes.insert(*call, class);
            }
            read.events.push(event.clone());
        }
        Line::Given(given) => {
            if let (Some(call), Some(class)) = (given.call, given.class) {
                read.classes.entry(call).or_insert(class);
            }
        }
        Line::Reconciled { call, receipt } => read.reconciled.push((*call, receipt.clone())),
        Line::Abandoned { call } => read.abandoned.push(*call),
        Line::Cleared { call } => read.cleared.push(*call),
        Line::Intent {
            call,
            tool,
            subject,
            ..
        } => read.intents.push((*call, tool.clone(), subject.clone())),
        Line::Unknown { .. } => {
            read.skipped_unknown = read.skipped_unknown.saturating_add(1);
        }
        Line::PictureSent(sent) => read.picture_sent.push(sent.clone()),
        Line::PictureSettled(settled) => read.picture_settled.push(settled.clone()),
        Line::PictureLeft(left) => read.picture_left.push(left.clone()),
        Line::TextWithheld(withheld) => read.text_withheld.push(withheld.clone()),
        Line::ComposeLook(look) => read.compose_looks.push(look.clone()),
        Line::Released(_)
        | Line::Report(_)
        | Line::Stood(_)
        | Line::OutOfRequests(_)
        | Line::Goal(_)
        | Line::ChangeOpen(_)
        | Line::ChangeClosed { .. }
        | Line::Fate(_)
        | Line::Asked { .. }
        | Line::External(_) => {}
    }
    read.stamps.push(meta);
    read.rows.push(line);
}

impl Read {
    pub fn uncertain(&self) -> Vec<CallId> {
        let calls: Vec<_> = self.intents.iter().map(|(call, ..)| *call).collect();
        let mut over: Vec<_> = self.settled().into_iter().map(|(call, _)| call).collect();
        over.extend(self.given_up());
        writfold_harness::replay::uncertain(&calls, &self.events, &over)
    }

    pub fn given_up(&self) -> Vec<CallId> {
        let gates = (self.intents.iter()).filter(|(_, tool, subject)| is_gate_run(tool, subject));
        let calls: Vec<_> = gates.map(|(call, ..)| *call).collect();
        let filed: Vec<_> = self.settled().into_iter().map(|(call, _)| call).collect();
        let mut open = writfold_harness::replay::uncertain(&calls, &self.events, &filed);
        open.retain(|call| self.abandoned.contains(call));
        open
    }

    pub fn settled(&self) -> Vec<(CallId, String)> {
        let gates = (self.intents.iter()).filter(|(_, tool, subject)| is_gate_run(tool, subject));
        let calls: Vec<_> = gates.map(|(call, ..)| *call).collect();
        let open = writfold_harness::replay::uncertain(&calls, &self.events, &[]);
        let first = |call: &CallId| self.reconciled.iter().find(|(done, _)| done == call);
        open.iter().filter_map(first).cloned().collect()
    }

    pub fn cut(&self) -> Vec<CallId> {
        let resumed = |row: &Line| {
            matches!(
                row,
                Line::Applied(Event::Uncertain(writfold_harness::event::Count::Carried))
            )
        };
        let Some(last) = self.rows.iter().rposition(resumed) else {
            return Vec::new();
        };
        let before = |row: &Line| match row {
            Line::Intent { call, .. } => Some(*call),
            _ => None,
        };
        let before: Vec<_> = self.rows.iter().take(last).filter_map(before).collect();
        let mut cut = self.uncertain();
        cut.retain(|call| before.contains(call));
        cut
    }

    #[cfg(test)]
    pub fn goal(&self) -> Option<writfold_harness_view::goal::Stated> {
        self.goal_with_left().map(|(stated, _)| stated)
    }

    pub fn goal_with_left(&self) -> Option<(writfold_harness_view::goal::Stated, Option<u64>)> {
        let mut open: Option<(writfold_harness_view::goal::Stated, Option<u64>)> = None;
        for row in &self.rows {
            let Line::Goal(happened) = row else {
                continue;
            };
            match happened {
                crate::goal::Happened::Set { stated, .. } => {
                    open = Some((stated.clone(), None));
                }
                crate::goal::Happened::More(added) => {
                    if let Some((stated, left)) = &mut open {
                        stated.requests = stated.granted().saturating_add(*added);
                        if let Some(n) = left {
                            *n = n.saturating_add(*added);
                        }
                    }
                }
                crate::goal::Happened::Left(n) => {
                    if let Some((_, left)) = &mut open {
                        *left = Some(*n);
                    }
                }
                crate::goal::Happened::Ended(_) => open = None,
            }
        }
        open
    }

    pub fn stood(&self) -> Option<&Stood> {
        self.rows.iter().rev().find_map(|row| match row {
            Line::Stood(stood) => Some(stood),
            _ => None,
        })
    }
}

pub fn read(at: &Path) -> Result<Option<Read>, String> {
    view(at).map_err(|why| match why {
        Refused::Damaged(line, why) => format!("damaged at line {line}: {why}"),
        Refused::Unreadable(why) => format!("{}: {why}", at.display()),
        why @ (Refused::Held | Refused::RequiresContract { .. }) => why.to_string(),
    })
}

pub fn view(at: &Path) -> Result<Option<Read>, Refused> {
    let bytes = match std::fs::read(at) {
        Ok(bytes) => bytes,
        Err(why) if why.kind() == ErrorKind::NotFound => return Ok(None),
        Err(why) => return Err(Refused::Unreadable(why.to_string())),
    };
    judged(&bytes, false).map(|(read, _)| Some(read))
}

pub fn peek(at: &Path) -> Result<Read, Refused> {
    let cannot = |why: std::io::Error| Refused::Unreadable(why.to_string());
    let mut file = Locked(File::open(at).map_err(cannot)?);
    let held = match file.0.try_lock_shared() {
        Ok(()) => false,
        Err(TryLockError::WouldBlock) => true,
        Err(TryLockError::Error(why)) => return Err(cannot(why)),
    };
    let mut bytes = Vec::new();
    if !held {
        file.0.read_to_end(&mut bytes).map_err(cannot)?;
    }
    drop(file);
    judged(&bytes, held).map(|(read, _)| read)
}
