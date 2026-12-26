//! A gate whose subject is a KB record (#295): `gate run NAME --record ID`
//! files a receipt that carries the record's id and the digest of its bytes
//! at the time (`subject.record`). Such a receipt is bound only for that
//! record in those bytes ([`writfold_core::gate::bound_record`]): a pass
//! taken for another record, or for the same record after it changed, is
//! not current. A repository judgment counts a record's receipts as
//! absent, and a record judgment counts a repository's the same way.
//!
//! The decisions are the kernel's; this module reads the record, files it
//! and gathers the facts ([`judge`]) a lifecycle's `[needs]` asks for.
use super::receipt::{Filed, Receipt, sha};
use super::status::{Filings, judge_gate_for};
use super::subject::{Subject, snapshot};
use crate::emit::Row;
use crate::error::{KbError, Result};
use crate::index::query::{self, Rec, Resolved};
use crate::session::Session;
use writfold_core::gate::{State, bound_record};

/// The record a receipt is about: its id and the digest of its bytes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct About {
    pub id: String,
    /// `sha256:<hex>` of the record file's bytes.
    pub digest: String,
}

impl About {
    /// `harbor-api@3f2a9c41d0b2`: the form a row or a line shows.
    pub fn shown(&self) -> String {
        let d = self.digest.strip_prefix("sha256:").unwrap_or(&self.digest);
        format!("{}@{}", self.id, d.get(..12).unwrap_or(d))
    }
}

/// Whether a receipt with `got` as its record subject is bound to a
/// judgment whose subject is `want`: both repository (neither names a
/// record), or both about the same record in the same bytes.
pub(crate) fn bound(want: Option<&About>, got: Option<&About>) -> bool {
    match (want, got) {
        (None, None) => true,
        (Some(w), Some(g)) => bound_record(
            true,
            g.id.as_bytes(),
            g.digest.as_bytes(),
            w.id.as_bytes(),
            w.digest.as_bytes(),
            true,
        ),
        _ => false,
    }
}

/// The record `named` is (one id, or an alias of one) and the digest of
/// its file's bytes now.
pub fn read(session: &Session<'_>, named: &str) -> Result<(Rec, About)> {
    let rec = match query::resolve(&session.conn, named)? {
        Resolved::One(rec) => *rec,
        Resolved::Many(found) => {
            let ids: Vec<&str> = found.iter().map(|r| r.id.as_str()).collect();
            return Err(KbError::Refused(format!(
                "{named:?} names {}; pass one ID",
                ids.join(", ")
            )));
        }
        Resolved::None => {
            return Err(KbError::Refused(format!("no record {named:?} in the KB")));
        }
    };
    let about = about(session, &rec)?;
    Ok((rec, about))
}

/// The record `rec` and the digest of its file's bytes now.
pub fn about(session: &Session<'_>, rec: &Rec) -> Result<About> {
    let bytes = crate::files::bytes(session.ws.root.join(&rec.path))
        .map_err(|e| KbError::Refused(format!("{} cannot be read ({e})", rec.path)))?;
    Ok(of_bytes(rec, &bytes))
}

/// The record as the given bytes of it: a write judges its gates against
/// the bytes it was computed from, never a second read (#324).
pub fn of_bytes(rec: &Rec, bytes: &[u8]) -> About {
    About {
        id: rec.id.clone(),
        digest: sha(bytes),
    }
}

/// What one gate stands at for one record.
pub struct Standing {
    pub state: State,
    /// The KB path of the receipt that decides it, when there is one.
    pub receipt: Option<String>,
}

/// Judge gate `id` for the record `about`: the newest bound receipt of the
/// run, compared with the present definition and the present content in
/// scope. Only a command gate can have a record subject; any other is an
/// `Err` that says why. A statement is never a passing check here.
pub fn judge(
    session: &Session<'_>,
    subject: &Subject,
    filings: &Filings,
    id: &str,
    about: &About,
) -> std::result::Result<Standing, String> {
    let d = super::def::find_repository(&session.ws.root, Some(&subject.top), id)
        .map_err(|e| format!("gate {id} cannot be judged: {e}"))?;
    if d.attested() || d.is_checklist() || d.run_record() {
        return Err(format!(
            "gate {id} runs no command, so it cannot be about a record"
        ));
    }
    let git = session
        .git
        .as_ref()
        .ok_or_else(|| "gates need Git".to_owned())?;
    let patterns = d.patterns();
    let wanted = |p: &str| writfold_core::scope::in_scope(&patterns, p);
    let mut now = snapshot(git, subject, &wanted).map_err(|e| e.to_string())?;
    now.attach(git, session.ws, patterns.iter().copied());
    let content = now.scoped(&patterns).digest;
    let valid = filings.parsed();
    let clock = super::pins::Clock::read(session);
    let at = super::base::At {
        subject,
        commit: &now.commit,
        names: super::base::names(valid.iter().map(|(_, r)| *r)),
    };
    let present = super::premises::Present::read(session, [&d], &at);
    let judged = judge_gate_for(
        d.clone(),
        &valid,
        filings,
        (&subject.name, Some(about)),
        &content,
        (&clock, &present),
    );
    Ok(Standing {
        state: judged.state,
        receipt: judged.receipt.map(|(f, _)| f.path.clone()),
    })
}

/// The newest valid receipt of each gate for each record, in judging
/// order: what `gate status` and `gate lines` show of record subjects.
fn newest(filings: &Filings) -> Vec<(&Filed, &Receipt)> {
    let mut out: Vec<(&Filed, &Receipt)> = Vec::new();
    for (f, r) in filings
        .parsed()
        .into_iter()
        .filter(|(_, r)| r.record.is_some())
    {
        out.retain(|(_, o)| (&o.gate, &o.record) != (&r.gate, &r.record));
        out.push((f, r));
    }
    out
}

/// One row per record-subject receipt that is the newest for its gate and
/// record.
pub fn rows(filings: &Filings) -> Vec<Row> {
    newest(filings)
        .into_iter()
        .filter_map(|(f, r)| {
            let about = r.record.as_ref()?;
            Some(Row {
                kind: "gate",
                id: r.gate.clone(),
                status: Some(r.outcome.name().into()),
                text: format!(
                    "{} {} {} record={}",
                    r.class,
                    r.outcome.name(),
                    super::receipt::ended(r),
                    about.shown()
                ),
                path: Some(f.path.clone()),
                line: Some(1),
                section: Some("gates"),
                ..Row::default()
            })
        })
        .collect()
}

/// The `gate lines` lines for record-subject receipts, none when there are
/// none. They are about records, not the repository, so they never change
/// the run's tally or exit status.
pub fn lines(filings: &Filings) -> String {
    let mut text = String::new();
    for (f, r) in newest(filings) {
        let Some(about) = &r.record else { continue };
        text.push_str(&format!(
            "{}: {} {} for record {} {}\n",
            r.gate,
            r.outcome.name(),
            super::receipt::ended(r),
            about.shown(),
            f.path
        ));
    }
    text
}
