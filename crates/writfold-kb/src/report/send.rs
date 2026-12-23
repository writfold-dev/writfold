//! The send of a draft (#890). Whether it may go is the proved kernel
//! (`sendable`, through [`verdict`]) and nothing else; what goes is the bytes
//! [`super::prepare`] shows,
//! whose digest an operator's answer names. `sending` is on disk before
//! anything leaves, and a draft is `sent` only once the issue has been read
//! back. The tracker is a port: [`super::Gh`] is the real one.
use super::posted;
use super::prepared::{Prepared, bytes, existing, verdict};
use super::store::Drafts;
use crate::deliver::config::Deny;
use crate::error::{KbError, Result};
use std::path::Path;
use writfold_core::native::approval::Standing;
use writfold_core::native::report::{State, Verdict};

/// Why the tracker gave no answer.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Unreached {
    /// No client, or one that is not signed in: nothing was asked of the
    /// tracker.
    NoClient,
    Failed(String),
}

/// What the send asks of the tracker.
pub trait Tracker {
    /// The address of an issue, open or closed, that holds `fingerprint`.
    /// Nothing but the fingerprint is sent.
    fn find(&mut self, fingerprint: &str) -> std::result::Result<Option<String>, Unreached>;
    /// Posts one issue with the body in `body`; its address.
    fn create(&mut self, title: &str, body: &Path) -> std::result::Result<String, Unreached>;
    /// The title and body the issue at `address` holds.
    fn read(&mut self, address: &str) -> std::result::Result<(String, String), Unreached>;
}

/// What a send came to.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Sent {
    /// Posted, and read back as the bytes that were approved.
    Posted { issue: String },
    /// The tracker already held the fault; nothing was posted.
    Known { issue: String },
    /// No client: the operator posts it from this address.
    Browser { address: String },
    /// Something left, and what became of it is not confirmed.
    Unconfirmed { issue: String, why: String },
    /// The kernel did not allow it; nothing left.
    Not(Verdict),
    /// The tracker failed; nothing is recorded as posted.
    Failed { why: String },
}

/// Writes `state` (and the issue) to the draft, if it still stands at `from`.
fn set(drafts: &Drafts, id: &str, from: State, state: State, issue: Option<&str>) -> Result<()> {
    let _held = drafts.lock()?;
    let mut record = existing(drafts, id)?;
    if record.state != from {
        return Err(KbError::Refused(format!(
            "report {id} was changed while it was being sent; look again"
        )));
    }
    record.state = state;
    if let Some(issue) = issue {
        record.issue = Some(issue.to_owned());
    }
    drafts.save(&record)
}

/// Sends the draft when the kernel allows it. `answer` is the digest an
/// operator's answer named; an answer for other bytes is none.
pub fn send(
    drafts: &Drafts,
    id: &str,
    (answer, standing, deny): (Option<&str>, Standing, &Deny),
    tracker: &mut dyn Tracker,
) -> Result<Sent> {
    let found = existing(drafts, id)?;
    let shown = bytes(found.clone(), true, deny);
    let answered = answer == Some(shown.digest.as_str());
    let going = match answered {
        true => shown,
        false => bytes(found, false, deny),
    };
    let allowed = verdict(&going, standing, answered);
    if allowed != Verdict::Send {
        return Ok(Sent::Not(allowed));
    }
    // The body is the host's own file, written before the draft says so.
    let file = drafts.body_file(id, &going.body)?;
    let out = leave(drafts, (&going, &file), answered, tracker);
    std::fs::remove_file(&file).ok();
    out
}

/// The part of a send in which something leaves; `sending` stands for it.
fn leave(
    drafts: &Drafts,
    (going, file): (&Prepared, &Path),
    answered: bool,
    tracker: &mut dyn Tracker,
) -> Result<Sent> {
    let id = going.record.id.as_str();
    set(drafts, id, going.record.state, State::Sending, None)?;
    let back = |state, issue| set(drafts, id, State::Sending, state, issue);
    match tracker.find(id) {
        Ok(Some(issue)) => {
            back(State::Known, Some(issue.as_str()))?;
            return Ok(Sent::Known { issue });
        }
        Ok(None) => {}
        // The operator read it, so they may post it by hand.
        Err(Unreached::NoClient) if answered => {
            back(State::Opened, None)?;
            let address = address(&going.title, &going.body);
            return Ok(Sent::Browser { address });
        }
        Err(why) => {
            back(State::Draft, None)?;
            return Ok(Sent::Failed { why: said(&why) });
        }
    }
    let issue = match tracker.create(&going.title, file) {
        Ok(issue) => issue,
        Err(why) => {
            back(State::Draft, None)?;
            return Ok(Sent::Failed { why: said(&why) });
        }
    };
    match tracker.read(&issue) {
        Ok((title, body)) => {
            back(State::Sent, Some(issue.as_str()))?;
            // A tracker may end lines its own way.
            let same = |a: &str, b: &str| a.replace('\r', "").trim_end() == b.trim_end();
            match same(&title, &going.title) && same(&body, &going.body) {
                true => Ok(Sent::Posted { issue }),
                false => Ok(Sent::Unconfirmed {
                    why: "the issue does not read as what was approved".to_owned(),
                    issue,
                }),
            }
        }
        // Still `sending`: the next look searches the tracker first.
        Err(why) => Ok(Sent::Unconfirmed {
            why: format!("it could not be read back: {}", said(&why)),
            issue,
        }),
    }
}

/// Settles a draft a crash or a failed read left `sending`, by looking at the
/// tracker: `sent` when it is there, `draft` when it is not. Nothing is
/// posted.
pub fn settle(drafts: &Drafts, id: &str, tracker: &mut dyn Tracker) -> Result<State> {
    let record = existing(drafts, id)?;
    if record.state != State::Sending {
        return Ok(record.state);
    }
    let found = tracker
        .find(id)
        .map_err(|why| KbError::Refused(format!("the tracker was not searched: {}", said(&why))))?;
    let state = match found {
        Some(_) => State::Sent,
        None => State::Draft,
    };
    set(drafts, id, State::Sending, state, found.as_deref())?;
    Ok(state)
}

fn said(why: &Unreached) -> String {
    match why {
        Unreached::NoClient => "gh is missing or not signed in".to_owned(),
        Unreached::Failed(why) => why.clone(),
    }
}

/// The tracker's new-issue address with the title and body filled in.
fn address(title: &str, body: &str) -> String {
    let encoded = |text: &str| -> String {
        (text.bytes())
            .map(
                |b| match b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                    true => char::from(b).to_string(),
                    false => format!("%{b:02X}"),
                },
            )
            .collect()
    };
    format!(
        "https://github.com/{}/issues/new?labels={}&title={}&body={}",
        posted::TRACKER,
        posted::LABEL,
        encoded(title),
        encoded(body)
    )
}

#[cfg(test)]
mod tests;
