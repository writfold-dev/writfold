//! Store admission under the single session lock, journal recovery on resume,
//! and RFC refusal messages (#1592, #1593).
use super::{Pictures, sha256_hex, store};
use crate::journal::picture::{PictureLeft, PictureSent, PictureSettled, SettledEnd};
use std::collections::{BTreeMap, BTreeSet};
use writfold_core::native::picture::{Admit, Kind, Refused, Why, admit};
use writfold_harness::{
    claim::Claimed,
    id::{AgentId, CallId},
    tool::{
        Picture,
        picture::{format_size, short_digest},
    },
    wants::Act,
};

/// Result of admitting and (if allowed) storing one picture read.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Admitted {
    /// Stored durably in `<git-dir>/writfold/pictures/<session>/<sha256>`.
    Stored(Picture),
    /// Model takes no pictures, or non-PNG kind: nothing stored.
    PathOnly,
    /// Refused by a picture limit or bar: nothing stored.
    Refused(Refused),
}

/// Picture state reconstructed from journal lines on resume.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Recovered {
    /// Pictures with a durable `picture_left` line: `(call, digest) -> (why, status)`.
    pub left: BTreeMap<(CallId, String), (Why, Option<u16>)>,
    /// Unsettled `picture_sent` digests: `(agent, digest) -> (request, model)`.
    pub unsettled: BTreeMap<(AgentId, String), (u64, String)>,
}

/// Input to [`Pictures::admit_and_store`].
pub struct Candidate<'a> {
    pub path: &'a str,
    pub kind: Kind,
    pub byte_len: u64,
    pub dims: Option<(u64, u64)>,
    /// File bytes when already read (may be empty if `byte_len > limits.bytes`
    /// or `kind != Kind::Png`, since oversized files are not read whole).
    pub bytes: &'a [u8],
}

impl Pictures {
    /// Judge a file read through `native::picture::admit` under the store's
    /// single lock, reserve session bytes and the agent's fresh-picture slot,
    /// write durably before returning, and roll back reservations on error.
    ///
    /// Takes `&Claimed` so no code path can write to the store without a held
    /// `Act::Read` claim (`DenyLeavesNothing`).
    pub fn admit_and_store(
        &self,
        claimed: &Claimed,
        agent: AgentId,
        cand: Candidate<'_>,
    ) -> Result<Admitted, String> {
        claimed.of(Act::Read)?;
        let digest = if cand.bytes.is_empty() {
            String::new()
        } else {
            sha256_hex(cand.bytes)
        };
        let (dir, add_bytes, fault, dims) = {
            let mut inner = self.lock();
            let model = inner
                .models
                .get(&agent)
                .cloned()
                .or_else(|| inner.default_model.clone());
            let takes = model
                .as_deref()
                .map_or(writfold_core::native::picture::Takes::Unstated, |id| {
                    crate::providers::models::takes(id)
                });
            let fresh = inner.fresh.get(&agent).copied().unwrap_or(0);
            let failures = match (&model, digest.is_empty()) {
                (Some(model), false) => inner
                    .failures
                    .get(&(digest.clone(), model.clone()))
                    .map_or(0, |reqs| u32::try_from(reqs.len()).unwrap_or(u32::MAX)),
                _ => 0,
            };
            let already = !digest.is_empty() && inner.on_disk.contains(&digest);
            let charge = if already { 0 } else { cand.byte_len };
            let stored_for_admit = if already { 0 } else { inner.stored_bytes };
            match admit(
                inner.limits,
                takes,
                cand.kind,
                cand.byte_len,
                cand.dims,
                stored_for_admit,
                fresh,
                failures,
            ) {
                Admit::PathOnly => return Ok(Admitted::PathOnly),
                Admit::Refuse(why) => return Ok(Admitted::Refused(why)),
                Admit::Store => {}
            }
            let Some(dir) = inner.dir.clone() else {
                return Err("the session has no picture store".to_owned());
            };
            let (w, h) = cand.dims.ok_or("missing picture dimensions")?;
            // Reserve both budgets before releasing the lock.
            inner.stored_bytes = inner.stored_bytes.saturating_add(charge);
            *inner.fresh.entry(agent).or_insert(0) = fresh.saturating_add(1);
            (dir, charge, inner.fault.clone(), (w, h))
        };
        if let Err(why) = store::write_atomic(&dir, &digest, cand.bytes, fault.as_ref()) {
            let mut inner = self.lock();
            inner.stored_bytes = inner.stored_bytes.saturating_sub(add_bytes);
            if let Some(count) = inner.fresh.get_mut(&agent) {
                *count = count.saturating_sub(1);
            }
            return Err(why);
        }
        {
            let mut inner = self.lock();
            inner.on_disk.insert(digest.clone());
        }
        Ok(Admitted::Stored(Picture {
            digest,
            kind: cand.kind,
            bytes: cand.byte_len,
            width: dims.0,
            height: dims.1,
            path: cand.path.to_owned(),
        }))
    }

    /// Whether `digest` was accepted by an answered request to `model`.
    pub fn is_accepted(&self, digest: &str, model: &str) -> bool {
        self.lock()
            .accepted
            .contains(&(digest.to_owned(), model.to_owned()))
    }

    /// Record that `digests` were accepted by an answered request to `model`.
    pub fn mark_accepted(&self, digests: &[String], model: &str) {
        let mut inner = self.lock();
        for digest in digests {
            inner.accepted.insert((digest.clone(), model.to_owned()));
        }
    }

    /// Record that `digest` failed in `request` for `model` (counted by request).
    pub fn record_failure(&self, digest: &str, model: &str, request: u64) {
        let mut inner = self.lock();
        inner
            .failures
            .entry((digest.to_owned(), model.to_owned()))
            .or_default()
            .insert(request);
    }

    /// Allocate the next monotonic picture-request ID.
    pub fn next_request_id(&self) -> u64 {
        let mut inner = self.lock();
        inner.next_request = inner.next_request.saturating_add(1);
        inner.next_request
    }

    /// Write and fsync `picture_sent` through the attached journal, if any.
    pub fn log_sent(&self, line: &PictureSent) -> Result<(), String> {
        let journal = self.lock().journal.clone();
        match journal {
            Some(j) => j.sent(line),
            None => Ok(()),
        }
    }

    /// Append `picture_settled` through the attached journal, if any.
    pub fn log_settled(&self, line: &PictureSettled) -> Result<(), String> {
        let journal = self.lock().journal.clone();
        match journal {
            Some(j) => j.settled(line),
            None => Ok(()),
        }
    }

    /// Write and fsync `picture_left` through the attached journal, if any.
    pub fn log_left(&self, line: &PictureLeft) -> Result<(), String> {
        let journal = self.lock().journal.clone();
        match journal {
            Some(j) => j.left(line),
            None => Ok(()),
        }
    }

    /// Reconstruct accepted digests, failure counts, request sequence, and
    /// left/unsettled maps from journal lines on resume (#1593).
    pub fn restore_from_journal(
        &self,
        sent: &[PictureSent],
        settled: &[PictureSettled],
        left: &[PictureLeft],
    ) -> Recovered {
        let mut inner = self.lock();
        let mut settled_map: BTreeMap<(AgentId, u64), SettledEnd> = BTreeMap::new();
        for s in settled {
            settled_map.insert((s.agent, s.request), s.end);
            inner.next_request = inner.next_request.max(s.request);
        }
        let mut recovered = Recovered::default();
        for s in sent {
            inner.next_request = inner.next_request.max(s.request);
            match settled_map.get(&(s.agent, s.request)) {
                Some(SettledEnd::Answered) => {
                    for d in &s.digests {
                        inner.accepted.insert((d.clone(), s.model.clone()));
                    }
                }
                Some(_) => {}
                None => {
                    for d in &s.digests {
                        recovered
                            .unsettled
                            .insert((s.agent, d.clone()), (s.request, s.model.clone()));
                    }
                }
            }
        }
        let mut seen_fail: BTreeMap<(String, String), BTreeSet<u64>> = BTreeMap::new();
        for l in left {
            inner.next_request = inner.next_request.max(l.request);
            recovered
                .left
                .entry((l.call, l.digest.clone()))
                .or_insert((l.why, l.status));
            if matches!(l.why, Why::Refused | Why::Failed | Why::Unknown)
                && let Some(model) = &l.model
            {
                seen_fail
                    .entry((l.digest.clone(), model.clone()))
                    .or_default()
                    .insert(l.request);
            }
        }
        for (key, reqs) in seen_fail {
            inner.failures.entry(key).or_default().extend(reqs);
        }
        recovered
    }
}

/// Exact RFC error string for each `Refused` reason (`docs/rfcs/2026-12-26-pictures-as-content.md`).
pub fn refusal_message(
    why: Refused,
    path: &str,
    bytes: u64,
    dims: Option<(u64, u64)>,
    digest: &str,
    limits: writfold_core::native::picture::Limits,
) -> String {
    match why {
        Refused::Barred => format!(
            "error: two requests that carried {path} (sha256:{}) failed; \
             it is not sent to this model again in this session; \
             next: a different copy, written with a command",
            short_digest(digest)
        ),
        Refused::Large => format!(
            "error: {path} is {} and a picture is at most {}; \
             next: write a smaller copy with a command, then read that",
            format_size(bytes),
            format_size(limits.bytes)
        ),
        Refused::Wide => match dims {
            Some((w, h)) if w > limits.side || h > limits.side => format!(
                "error: {path} is {w}\u{00d7}{h} and a side is at most {}; \
                 next: write a smaller copy with a command, then read that",
                limits.side
            ),
            Some((w, h)) => format!(
                "error: {path} is {w}\u{00d7}{h} and a picture is at most {} pixels; \
                 next: write a smaller copy with a command, then read that",
                commas(limits.pixels)
            ),
            None => format!(
                "error: {path} exceeds the picture size limit; \
                 next: write a smaller copy with a command, then read that"
            ),
        },
        Refused::Unread => format!(
            "error: the size of {path} could not be read from its start; \
             next: write a smaller copy with a command, then read that"
        ),
        Refused::Crowded => format!(
            "error: the next request already brings four new pictures; \
             next: read {path} in a later step"
        ),
        Refused::Full => format!(
            "error: this session keeps at most {} of pictures; next: a new session",
            format_size(limits.store)
        ),
    }
}

fn commas(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (at, ch) in digits.chars().rev().enumerate() {
        if at > 0 && at % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}
