//! The reading verbs whose answer is a text of its own, not rows: `repos
//! --need-blobs` and `vocab fmt --stdout`; and the `vocab` verbs that
//! [`crate::read`] answers beside the listing and the check. Tested IO.
use crate::Request;
use crate::emit::{Answer, Output};
use crate::error::Result;
use crate::request::Verb;
use crate::session::Session;
use crate::{govern, verbs, vocab};

/// The output of a verb that prints without rows or a trailer; `None` for
/// every other request. `--json` keeps the envelope.
pub(crate) fn raw(session: &Session<'_>, request: &Request) -> Result<Option<Output>> {
    Ok(match request.verb {
        Verb::Repos {
            need_blobs: true, ..
        } => Some(Output {
            text: verbs::repos::need_blobs(session)?,
            exit: 0,
            report: None,
            shown: None,
            drawn: None,
        }),
        Verb::VocabFmt { stdout: true, .. } if !request.json => vocab::fmt_cmd::raw_stdout(session),
        _ => None,
    })
}

/// `vocab fmt --stdout` as an envelope, and `vocab check --since REV`.
pub(crate) fn vocab(
    session: &Session<'_>,
    verb: &Verb,
) -> Result<(Answer, &'static str, Vec<String>)> {
    let words = |all: &[&str]| all.iter().map(|w| (*w).to_owned()).collect();
    Ok(match verb {
        Verb::VocabSince { since } => (
            govern::vocab_since::answer(session, since)?,
            "vocab",
            words(&["check", "--since", since]),
        ),
        _ => (
            vocab::fmt_cmd::answer_stdout(session),
            "vocab",
            words(&["fmt", "--stdout"]),
        ),
    })
}
