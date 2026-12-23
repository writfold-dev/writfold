//! The send of a draft (#890). Whether it may go is the proved kernel
//! (`sendable`, through [`verdict`]) and nothing else; what goes is the bytes
//! [`super::prepare`] shows, whose digest an operator's answer names. The
//! tracker is searched while the draft still stands where it was; `sending`
//! is on disk before anything leaves; a draft is `sent` only once the issue
//! has been read back. Anything that may have reached the tracker stays
//! `sending` until the tracker says. The tracker is a port: [`super::Gh`] is
//! the real one.
use super::posted;
use super::prepared::{Prepared, bytes, existing, verdict};
use super::store::Drafts;
use crate::deliver::config::Deny;
use crate::error::{KbError, Result};
use writfold_core::native::approval::Standing;
use writfold_core::native::report::{State, Verdict};

/// Why the tracker gave no answer.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Unreached {
    /// No client, or one that is not signed in: nothing was asked of the
    /// tracker.
    NoClient,
    /// The client did not start: nothing was asked of the tracker.
    NotStarted(String),
    /// It was asked, or may have been, and gave no answer to go by.
    Failed(String),
}

/// What the send asks of the tracker.
pub trait Tracker {
    /// `OWNER/NAME`, for an address the operator posts from.
    fn name(&self) -> &str;
    /// The address of an issue, open or closed, whose body holds
    /// `fingerprint`, by the tracker's search. Nothing but the fingerprint is
    /// sent.
    fn find(&mut self, fingerprint: &str) -> std::result::Result<Option<String>, Unreached>;
    /// The same among the newest issues, listed and not searched: a search
    /// lags behind a new issue.
    fn newest(&mut self, fingerprint: &str) -> std::result::Result<Option<String>, Unreached>;
    /// Posts one issue with these bytes; its address.
    fn create(&mut self, title: &str, body: &str) -> std::result::Result<String, Unreached>;
    /// The title and body the issue at `address` holds.
    fn read(&mut self, address: &str) -> std::result::Result<(String, String), Unreached>;
}

/// Whether an issue's body names this fault.
pub(super) fn holds(body: &str, fingerprint: &str) -> bool {
    body.split(|c: char| !c.is_ascii_alphanumeric())
        .any(|word| word == fingerprint)
}

/// What a send came to.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Sent {
    /// Posted, and read back as the bytes that were approved.
    Posted { issue: String },
    /// Posted, and the issue does not read as what was approved.
    Differs { issue: String },
    /// The tracker already held the fault; nothing was posted.
    Known { issue: String },
    /// No client: the operator posts it from this address. `whole` when the
    /// address holds the text too.
    Browser { address: String, whole: bool },
    /// Something left, or may have, and what became of it is not confirmed.
    /// The draft stays `sending`.
    Unconfirmed { issue: Option<String>, why: String },
    /// The kernel did not allow it; nothing left.
    Not(Verdict),
    /// Nothing left; nothing is recorded as posted.
    Failed { why: String },
}

/// What a look for a draft left `sending` found.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Settled {
    /// The tracker holds it: `sent`.
    Sent { issue: String },
    /// The tracker's newest issues were listed and none holds it: `draft`.
    Waits,
    /// It could not be told; the draft stays `sending`.
    NotYet { why: String },
    /// It was not waiting on a send.
    Elsewhere,
}

/// Writes `state` (and the issue) to the draft, if it still stands at `from`
/// and, where a digest is given, still reads as the bytes it names.
fn set(
    drafts: &Drafts,
    id: &str,
    (from, digest): (State, Option<&str>),
    state: State,
    issue: Option<&str>,
) -> Result<()> {
    let _held = drafts.lock()?;
    let mut record = existing(drafts, id)?;
    let changed = digest.is_some_and(|digest| {
        let none = Deny {
            audience: String::new(),
            path: None,
            rules: Vec::new(),
        };
        bytes(record.clone(), true, &none).digest != digest
    });
    if record.state != from || changed {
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
/// operator's answer named; an answer for other bytes is none. An `Err` is
/// always from before anything left.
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
        false => bytes(found.clone(), false, deny),
    };
    let allowed = verdict(&going, standing, answered);
    if allowed != Verdict::Send {
        return Ok(Sent::Not(allowed));
    }
    // What the claim compares with: the draft as it reads now.
    let read = bytes(found, true, deny).digest;
    let from = going.record.state;
    let claim = |state, issue| set(drafts, id, (from, Some(read.as_str())), state, issue);
    match tracker.find(id) {
        Ok(Some(issue)) => {
            claim(State::Known, Some(issue.as_str()))?;
            return Ok(Sent::Known { issue });
        }
        Ok(None) => {}
        // The operator read it, so they may post it by hand.
        Err(Unreached::NoClient) if answered => {
            if from != State::Opened {
                claim(State::Opened, None)?;
            }
            let (address, whole) = address(tracker.name(), &going.title, &going.body);
            return Ok(Sent::Browser { address, whole });
        }
        Err(why) => return Ok(Sent::Failed { why: said(&why) }),
    }
    claim(State::Sending, None)?;
    post(drafts, &going, tracker)
}

/// The part of a send in which something leaves; `sending` stands for it.
fn post(drafts: &Drafts, going: &Prepared, tracker: &mut dyn Tracker) -> Result<Sent> {
    let id = going.record.id.as_str();
    let sending = (State::Sending, None);
    let issue = match tracker.create(&going.title, &going.body) {
        Ok(issue) => issue,
        // Only what is certain to have asked nothing gives the draft back.
        Err(why @ (Unreached::NoClient | Unreached::NotStarted(_))) => {
            set(drafts, id, sending, State::Draft, None)?;
            return Ok(Sent::Failed { why: said(&why) });
        }
        Err(why @ Unreached::Failed(_)) => {
            return Ok(Sent::Unconfirmed {
                issue: None,
                why: said(&why),
            });
        }
    };
    let unsure = |why: String| Sent::Unconfirmed {
        issue: Some(issue.clone()),
        why,
    };
    // The address is kept first: it is what a later look reads.
    if let Err(why) = set(drafts, id, sending, State::Sending, Some(&issue)) {
        return Ok(unsure(why.to_string()));
    }
    let (title, body) = match tracker.read(&issue) {
        Ok(read) => read,
        Err(why) => return Ok(unsure(format!("it could not be read back: {}", said(&why)))),
    };
    if let Err(why) = set(drafts, id, sending, State::Sent, None) {
        return Ok(unsure(why.to_string()));
    }
    // A tracker may end lines its own way.
    let same = |a: &str, b: &str| a.replace('\r', "").trim_end() == b.trim_end();
    Ok(
        match same(&title, &going.title) && same(&body, &going.body) {
            true => Sent::Posted { issue },
            false => Sent::Differs { issue },
        },
    )
}

/// Settles a draft a send left `sending`, by looking at the tracker. Nothing
/// is posted.
pub fn settle(drafts: &Drafts, id: &str, tracker: &mut dyn Tracker) -> Result<Settled> {
    let record = existing(drafts, id)?;
    if record.state != State::Sending {
        return Ok(Settled::Elsewhere);
    }
    let found = match &record.issue {
        // The tracker gave this address: only reading it can speak.
        Some(issue) => tracker.read(issue).map(|_| Some(issue.clone())),
        None => tracker.newest(id),
    };
    let sending = (State::Sending, None);
    match found {
        Ok(Some(issue)) => {
            set(drafts, id, sending, State::Sent, Some(&issue))?;
            Ok(Settled::Sent { issue })
        }
        Ok(None) => {
            set(drafts, id, sending, State::Draft, None)?;
            Ok(Settled::Waits)
        }
        Err(why) => Ok(Settled::NotYet { why: said(&why) }),
    }
}

fn said(why: &Unreached) -> String {
    match why {
        Unreached::NoClient => "gh is missing or not signed in".to_owned(),
        Unreached::NotStarted(why) | Unreached::Failed(why) => why.clone(),
    }
}

/// The longest address GitHub is given.
const ADDRESS: usize = 8_000;

/// The tracker's new-issue address with the title and body filled in, or
/// with the title alone when that is too long; and whether it holds both.
fn address(tracker: &str, title: &str, body: &str) -> (String, bool) {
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
    let short = format!(
        "https://github.com/{}/issues/new?labels={}&title={}",
        tracker,
        posted::LABEL,
        encoded(title)
    );
    let whole = format!("{short}&body={}", encoded(body));
    match whole.len() <= ADDRESS {
        true => (whole, true),
        false => (short, false),
    }
}

#[cfg(test)]
mod tests;
