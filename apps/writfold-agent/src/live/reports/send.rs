//! The send of a draft, on the session's thread (#890): judged at the
//! publish site, said in the journal, and only then given to the library,
//! which asks the proved kernel and talks to `gh`.
use super::{Job, Said, deny};
use crate::live::Asked;
use crate::{core_policy::CorePolicy, journal::FileJournal, session::Where};
use writfold_core::native::approval::Standing;
use writfold_core::native::report::{State, Verdict, Why};
use writfold_kb::report::{self, Drafts, Gh, Sent};

const HEAD: &str = "Report";
const NOTHING: &str = "complete \u{b7} nothing was posted";

fn head(sent: bool, id: &str) -> String {
    let what = if sent { "sent" } else { "not sent" };
    format!("{HEAD}({what} {id})")
}

fn not_sent(id: &str, why: &str) -> Said {
    Said {
        head: head(false, id),
        rows: vec![why.to_owned(), NOTHING.to_owned()],
    }
}

fn refused(verdict: Verdict) -> &'static str {
    match verdict {
        Verdict::Send => "it may be sent",
        Verdict::Ask => "it changed since you read it; look at it again",
        Verdict::Refuse(Why::Off) => "reports are off",
        Verdict::Refuse(Why::NotOurs) => "the fault is not Writfold's",
        Verdict::Refuse(Why::Denied) => "your deny list refuses it",
        Verdict::Refuse(Why::Unresolved) => "an earlier send was not confirmed",
        Verdict::Refuse(Why::Closed) => "it no longer waits",
    }
}

/// What the operator is told a send came to.
fn said(id: &str, title: &str, sent: Sent) -> Said {
    let done = |sent: bool, rows: Vec<String>| Said {
        head: head(sent, id),
        rows,
    };
    match sent {
        Sent::Posted { issue } => done(
            true,
            vec![
                title.to_owned(),
                issue,
                "complete \u{b7} posted by gh as you \u{b7} approved once by you".to_owned(),
            ],
        ),
        Sent::Known { issue } => done(
            false,
            vec![
                format!("already on the tracker, with the same fingerprint: {issue}"),
                format!("{NOTHING} \u{b7} the draft is marked with the issue"),
            ],
        ),
        Sent::Browser { address } => done(
            false,
            vec![
                "gh is missing or not signed in; open this address to post it:".to_owned(),
                address,
                format!("then: writfold kb reports sent {id} --ref URL"),
                format!("{NOTHING} by Writfold \u{b7} the draft is marked opened"),
            ],
        ),
        Sent::Unconfirmed { issue, why } => done(
            true,
            vec![
                title.to_owned(),
                issue,
                format!("not confirmed: {why}"),
                "open the draft under /reports to look at the tracker again".to_owned(),
            ],
        ),
        Sent::Not(verdict) => not_sent(id, refused(verdict)),
        Sent::Failed { why } => not_sent(id, &why),
    }
}

fn post(
    drafts: &Drafts,
    (policy, file): (&mut CorePolicy, &mut FileJournal),
    (id, digest): (&str, &str),
) -> Result<Said, String> {
    policy.report_send(id)?;
    let title = report::prepare(drafts, id, &deny())
        .map_err(|why| why.to_string())?
        .title;
    file.report_sending(id, digest)?;
    // The effect asks: `[effects] report` is not read yet (#892).
    let answer = (Some(digest), Standing::Ask, &deny());
    let sent =
        report::send(drafts, id, answer, &mut Gh::default()).map_err(|why| why.to_string())?;
    Ok(said(id, &title, sent))
}

/// A draft a send left `sending`: the tracker is searched, nothing is posted.
fn settle(drafts: &Drafts, id: &str) -> Result<Said, String> {
    let state = report::settle(drafts, id, &mut Gh::default()).map_err(|why| why.to_string())?;
    let found = match state {
        State::Sent => "the tracker holds it: the draft is marked sent",
        State::Draft => "the tracker does not hold it: the draft waits again",
        State::Sending | State::Opened | State::Known | State::Dropped => {
            "the draft is no longer waiting on a send"
        }
    };
    Ok(Said {
        head: format!("{HEAD}(looked {id})"),
        rows: vec![found.to_owned(), NOTHING.to_owned()],
    })
}

/// Do what was asked, and answer.
pub fn answer((job, to): Asked, at: &Where, policy: &mut CorePolicy, file: &mut FileJournal) {
    let said = run(at, (policy, file), &job);
    #[expect(
        clippy::let_underscore_must_use,
        reason = "a closed channel means the terminal has gone, and there is no one left to tell"
    )]
    let _ = to.send(said);
}

/// `job`, for the KB of this session.
fn run(at: &Where, held: (&mut CorePolicy, &mut FileJournal), job: &Job) -> Said {
    let id = match job {
        Job::Post { id, .. } | Job::Settle { id } => id,
    };
    let done = report::drafts_at(&at.kb, &at.cwd)
        .map_err(|why| why.to_string())
        .and_then(|drafts| match job {
            Job::Post { digest, .. } => post(&drafts, held, (id, digest)),
            Job::Settle { .. } => settle(&drafts, id),
        });
    done.unwrap_or_else(|why| not_sent(id, &why))
}

#[cfg(test)]
mod tests;
