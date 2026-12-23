//! The send of a draft, on the session's thread (#890): judged at the
//! publish site, said in the journal, and only then given to the library,
//! which asks the proved kernel and talks to `gh`.
use super::{Job, Said, deny};
use crate::live::Asked;
use crate::{core_policy::CorePolicy, journal::FileJournal, session::Where};
use writfold_core::native::approval::Standing;
use writfold_core::native::report::{Verdict, Why};
use writfold_kb::report::{self, Drafts, Gh, Sent, Settled};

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
        Sent::Differs { issue } => done(
            true,
            vec![
                title.to_owned(),
                issue,
                "posted by gh as you, but the issue does not read as what you approved".to_owned(),
                format!("compare it with: writfold kb reports show {id} --posted"),
                "then edit or close the issue on GitHub; Writfold does not post it again"
                    .to_owned(),
            ],
        ),
        Sent::Known { issue } => done(
            false,
            vec![
                format!("already on the tracker, with the same fingerprint: {issue}"),
                format!("{NOTHING} \u{b7} the draft is marked with the issue"),
            ],
        ),
        Sent::Browser { address, whole } => done(false, by_hand(id, address, whole)),
        Sent::Unconfirmed { issue, why } => Said {
            head: format!("{HEAD}(not confirmed {id})"),
            rows: (std::iter::once(title.to_owned()).chain(issue))
                .chain([
                    format!("not confirmed: {why}"),
                    "it may be on the tracker; open the draft under /reports to look again"
                        .to_owned(),
                ])
                .collect(),
        },
        Sent::Not(verdict) => not_sent(id, refused(verdict)),
        Sent::Failed { why } => not_sent(id, &why),
    }
}

/// What the operator does with an address, having no client that posts.
fn by_hand(id: &str, address: String, whole: bool) -> Vec<String> {
    let opening = "gh is missing or not signed in; open this address to post it:";
    let text = (!whole).then(|| {
        format!(
            "the text is too long for an address: copy it from writfold kb reports show {id} --posted"
        )
    });
    (std::iter::once(opening.to_owned()).chain([address]))
        .chain(text)
        .chain([
            format!("then: writfold kb reports sent {id} --ref URL"),
            format!("{NOTHING} by Writfold \u{b7} the draft is marked opened"),
        ])
        .collect()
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

/// What a look for a draft left `sending` came to. Nothing is posted.
fn looked(id: &str, found: Settled) -> Said {
    let mut rows = match found {
        Settled::Sent { issue } => vec![
            "the tracker holds it: the draft is marked sent".to_owned(),
            issue,
        ],
        Settled::Waits => {
            vec!["the tracker's newest issues do not hold it: the draft waits again".to_owned()]
        }
        Settled::NotYet { why } => vec![
            format!("not found yet: {why}"),
            "the draft stays sending; open it again later".to_owned(),
        ],
        Settled::Elsewhere => vec!["the draft is no longer waiting on a send".to_owned()],
    };
    rows.push("complete \u{b7} this look posted nothing".to_owned());
    Said {
        head: format!("{HEAD}(looked {id})"),
        rows,
    }
}

fn settle(drafts: &Drafts, id: &str) -> Result<Said, String> {
    let found = report::settle(drafts, id, &mut Gh::default()).map_err(|why| why.to_string())?;
    Ok(looked(id, found))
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
