//! Citation freshness. Code citations are checked against a local clone of
//! the cited repository at `origin/HEAD` (else `HEAD`); v1 never fetches.
//! Record and decision citations compare the cited state with the index;
//! every other kind is fresh until `seen + ttl`, with the lifetime, the
//! freshness rule and required fields a kind declaration may give
//! ([`kinds`]). A kind declared `checked` is asked of an external checker,
//! by `kb stale` only ([`checker`]).
mod across;
mod ahead;
pub mod behind;
pub mod checker;
pub(crate) mod cites;
mod code;
pub mod effective;
mod failed;
pub mod kind_check;
pub mod kinds;
mod pin_receipt;
pub(crate) use pin_receipt::plan as pin_plan;
pub(crate) mod partial;
mod pinned;
mod rename;
pub mod repos;
mod side;
pub mod span;
pub mod target;
pub(crate) mod unscanned;
pub(crate) mod vocab_cite;

pub(crate) use code::valid_path as code_path;
pub(crate) use pinned::full as full_rev;

use crate::error::Result;
use crate::session::Session;

/// One stored citation, as the index holds it.
#[derive(Clone, Debug, Default)]
pub struct Cite {
    pub path: String,
    pub ord: u32,
    pub line: u32,
    pub kind: Option<String>,
    pub repo: Option<String>,
    pub rev: Option<String>,
    pub cpath: Option<String>,
    pub first: Option<u32>,
    pub last: Option<u32>,
    pub blob: Option<String>,
    pub span: Option<String>,
    pub seen: Option<String>,
    pub ttl: Option<String>,
    pub state: Option<String>,
    pub marked: Option<String>,
    pub malformed: Option<String>,
    pub fields: String,
    pub raw: String,
}

impl Cite {
    /// The token's fields as written: what a `writfold-checker/1` request
    /// and a `stale --json` row carry. Empty for a token that was not read.
    pub(crate) fn sent_fields(&self) -> serde_json::Value {
        serde_json::from_str(&self.fields).unwrap_or_else(|_| serde_json::json!({}))
    }
}

impl Cite {
    /// A token read from text that is not indexed (a draft, a Weft
    /// citation), filed under `path` at position `ord`.
    pub fn from_citation(path: &str, ord: usize, c: crate::model::Citation) -> Self {
        Self {
            path: path.to_owned(),
            ord: u32::try_from(ord).unwrap_or(u32::MAX),
            line: c.line,
            kind: c.kind,
            repo: c.repo,
            rev: c.rev,
            cpath: c.path,
            first: c.first,
            last: c.last,
            blob: c.blob,
            span: c.span,
            seen: c.seen,
            ttl: c.ttl,
            state: c.state,
            marked: c.marked,
            malformed: c.malformed,
            fields: c.fields,
            raw: c.raw,
        }
    }

    pub fn field(&self, key: &str) -> Option<String> {
        let value: serde_json::Value = serde_json::from_str(&self.fields).ok()?;
        value.get(key)?.as_str().map(str::to_owned)
    }
}

/// Exactly one verdict per citation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Verdict {
    Fresh,
    Moved {
        path: Option<String>,
        first: u32,
        last: u32,
    },
    Changed {
        detail: Option<String>,
    },
    Gone {
        detail: Option<String>,
    },
    Expired,
    /// A vocabulary citation whose declaration is now under another
    /// name (#306).
    Renamed {
        to: String,
    },
    Unverifiable(String),
    /// An authored `stale=` mark, passed through.
    Marked(String),
    /// Past `seen + ttl` (offline mode only).
    Due,
}

impl Verdict {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Fresh => "fresh",
            Self::Moved { .. } => "moved",
            Self::Changed { .. } => "changed",
            Self::Gone { .. } => "gone",
            Self::Expired => "expired",
            Self::Renamed { .. } => "renamed",
            Self::Unverifiable(_) => "unverifiable",
            Self::Marked(_) => "marked",
            Self::Due => "due",
        }
    }
}

/// A verdict and the repository head it was computed at (or `seen` for
/// time-based kinds).
#[derive(Clone, Debug)]
pub struct Checked {
    pub verdict: Verdict,
    pub head: String,
    /// Set when the verdict was read from a check receipt: checked
    /// elsewhere, and when.
    pub recorded: Option<Recorded>,
}

/// Where a verdict read from a check receipt came from.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Recorded {
    /// The receipt's `checked_at`, as written.
    pub checked_at: String,
    /// The receipt file, relative to the KB root.
    pub path: String,
    pub checker: String,
    pub version: Option<String>,
}

/// What one judgement of citations found: the verdicts, this run's
/// checker answers (empty unless asked) and the receipts read.
pub struct Judged {
    pub checked: Vec<Checked>,
    pub answers: checker::Answers,
    pub receipts: checker::Receipts,
    /// Which checker was asked, for how long and how it ended.
    pub asked: Vec<checker::Asked>,
    /// The checkers whose verdicts this run does not keep (#1280).
    pub stored: Vec<checker::Stored>,
}

/// Classify every citation. `offline` reads no repository and reports only
/// authored marks and due TTLs. Checked kinds read the verdict `kb stale`
/// cached, or a check receipt; nothing here runs a checker.
pub fn check(session: &Session<'_>, cites: &[Cite], offline: bool) -> Result<Vec<Checked>> {
    Ok(judged(session, cites, offline, None)?.checked)
}

/// [`check`], first asking each declared checker about its kind's tokens
/// (unless `offline`). `writfold kb stale` is its only caller.
pub fn check_asking(session: &Session<'_>, cites: &[Cite], offline: bool) -> Result<Judged> {
    let free = &checker::Checkers::Free;
    judged(session, cites, offline, (!offline).then_some(free))
}

/// Judge `cites`, asking the checkers as `ask` lets them start; the Git verdicts are
/// worked out while they run. Receipts are read once, for the checked kinds
/// among the citations.
pub fn judged(
    session: &Session<'_>,
    cites: &[Cite],
    offline: bool,
    ask: Option<&checker::Checkers>,
) -> Result<Judged> {
    let kinds = kinds::read(&session.ws.root)?;
    let code: Vec<usize> = match offline {
        true => Vec::new(),
        false => (0..cites.len())
            .filter(|index| pinned_to_git(&cites[*index]))
            .collect(),
    };
    let (git, (answers, asked, stored)) = match ask {
        Some(how) if checker::spawn::at_once() == 1 => {
            let answered = checker::ask(&session.ws.root, &kinds, cites, how);
            (code::check(session, cites, &code), answered)
        }
        Some(how) => std::thread::scope(|scope| {
            let root = &session.ws.root;
            let asking = scope.spawn(|| checker::ask(root, &kinds, cites, how));
            let git = code::check(session, cites, &code);
            let answered = asking
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
            (git, answered)
        }),
        None => (code::check(session, cites, &code), Default::default()),
    };
    let wanted = cites.iter().filter_map(|c| c.kind.as_deref());
    let receipts = checker::Receipts::load(&session.ws.root, &kinds, wanted);
    let mut out: Vec<Option<Checked>> = vec![None; cites.len()];
    for (index, checked) in git? {
        out[index] = Some(checked);
    }
    let checked = judge(session, &kinds, cites, offline, &answers, &receipts, out)?;
    Ok(Judged {
        checked,
        answers,
        receipts,
        asked,
        stored,
    })
}

/// Whether the citation's verdict comes from Git ([`code::check`]).
fn pinned_to_git(cite: &Cite) -> bool {
    cite.malformed.is_none()
        && !dirty(cite)
        && matches!(cite.kind.as_deref(), Some("code" | "gate"))
}

fn dirty(cite: &Cite) -> bool {
    cite.blob
        .as_deref()
        .is_some_and(|blob| blob.starts_with("dirty:sha256:"))
}

/// The verdict of every citation not judged from Git already (those are in
/// `out`).
fn judge(
    session: &Session<'_>,
    kinds: &kinds::Kinds,
    cites: &[Cite],
    offline: bool,
    answers: &checker::Answers,
    receipts: &checker::Receipts,
    mut out: Vec<Option<Checked>>,
) -> Result<Vec<Checked>> {
    let mut lookup = None;
    let checks = checker::cache::Lookup::default();
    for (index, cite) in cites.iter().enumerate() {
        if let Some(reason) = &cite.malformed {
            out[index] = Some(unverifiable(format!("malformed: {reason}")));
        } else if dirty(cite) {
            out[index] = Some(unverifiable(
                "dirty working-tree bytes are not pinned to a commit".into(),
            ));
        } else if offline {
            out[index] = Some(offline_verdict(session, kinds, cite, receipts, &checks)?);
        } else {
            match cite.kind.as_deref() {
                Some("code" | "gate") => {}
                Some("vocab") => {
                    let lookup = lookup.get_or_insert_with(|| {
                        crate::vocab::cited::Lookup::new(session.vocabulary())
                    });
                    let head = session.pin.label();
                    out[index] = Some(vocab_cite::check(lookup, cite, &head));
                }
                _ => out[index] = Some(other(session, kinds, cite, answers, receipts, &checks)?),
            }
        }
    }
    Ok(cites
        .iter()
        .zip(out)
        .map(|(cite, checked)| {
            let checked = checked.unwrap_or_else(|| unverifiable("not checked".into()));
            marked(cite, checked)
        })
        .collect())
}

fn unverifiable(reason: String) -> Checked {
    Checked {
        verdict: Verdict::Unverifiable(reason),
        head: "none".into(),
        recorded: None,
    }
}

/// An authored mark wins over every verdict except changed, gone and
/// expired, which say more (decided by the kernel in `writfold-core`).
fn marked(cite: &Cite, checked: Checked) -> Checked {
    let Some(mark) = &cite.marked else {
        return checked;
    };
    match writfold_core::verdict::with_mark(kernel(&checked.verdict), true) {
        writfold_core::verdict::Verdict::Marked => Checked {
            verdict: Verdict::Marked(mark.clone()),
            head: checked.head,
            recorded: checked.recorded,
        },
        _ => checked,
    }
}

/// The kernel's name for a verdict.
pub(crate) fn kernel(verdict: &Verdict) -> writfold_core::verdict::Verdict {
    use writfold_core::verdict::Verdict as K;
    match verdict {
        Verdict::Fresh => K::Fresh,
        Verdict::Moved { path: Some(_), .. } => K::Renamed,
        Verdict::Moved { .. } => K::Moved,
        Verdict::Changed { .. } => K::Changed,
        Verdict::Gone { .. } => K::Gone,
        Verdict::Expired => K::Expired,
        Verdict::Renamed { .. } => K::Renamed,
        Verdict::Unverifiable(_) => K::Unverifiable,
        Verdict::Marked(_) => K::Marked,
        Verdict::Due => K::Due,
    }
}

/// Offline: a due TTL, or a checked kind's cached verdict older than its
/// `max_age`; else fresh.
fn offline_verdict(
    session: &Session<'_>,
    kinds: &kinds::Kinds,
    cite: &Cite,
    receipts: &checker::Receipts,
    checks: &checker::cache::Lookup,
) -> Result<Checked> {
    if let Some(kind) = cite.kind.as_deref().filter(|k| kinds.checker(k).is_some())
        && let Some(expired) = checker::expired_with(checks, session, kinds, kind, cite, receipts)?
    {
        return Ok(expired);
    }
    let due = kinds::due(kinds, cite, session.now);
    let verdict = if due { Verdict::Due } else { Verdict::Fresh };
    Ok(Checked {
        verdict,
        head: "offline".into(),
        recorded: None,
    })
}

/// Record, decision and time-based citations.
fn other(
    session: &Session<'_>,
    kinds: &kinds::Kinds,
    cite: &Cite,
    answers: &checker::Answers,
    receipts: &checker::Receipts,
    checks: &checker::cache::Lookup,
) -> Result<Checked> {
    let head = session.pin.label();
    let state_of = |id: Option<String>, by_path: bool| -> Result<Checked> {
        let Some(id) = id else {
            return Ok(unverifiable(format!(
                "missing {}=",
                if by_path { "path" } else { "id" }
            )));
        };
        let column = if by_path { "path" } else { "id" };
        let sql =
            format!("SELECT status, path FROM records WHERE {column} = ?1 ORDER BY id LIMIT 1");
        let id = if by_path {
            id
        } else {
            format!("proposal/{id}")
        };
        let row: Option<(Option<String>, String)> = rusqlite::OptionalExtension::optional(
            session
                .conn
                .query_row(&sql, [id], |r| Ok((r.get(0)?, r.get(1)?))),
        )?;
        let at = (row.as_ref()).map(|(s, p)| (s.as_deref(), p.as_str()));
        let found = row.as_ref().map(|(s, _)| s.clone());
        let verdict = match (found, &cite.state) {
            (None, _) => Verdict::Gone { detail: None },
            (Some(None), _) => Verdict::Unverifiable("record has no status".into()),
            (Some(Some(now)), Some(cited)) if &now != cited => Verdict::Changed {
                detail: Some(format!("state {cited} → {now}")),
            },
            _ => Verdict::Fresh,
        };
        Ok(Checked {
            verdict: crate::revision::pinned(session, cite, at, verdict),
            head: head.clone(),
            recorded: None,
        })
    };
    match cite.kind.as_deref() {
        None => Ok(unverifiable("missing kind=".into())),
        Some("record") => state_of(cite.cpath.clone(), true),
        Some("proposal") => state_of(cite.field("id"), false),
        Some(kind) if kinds.checker(kind).is_some() => {
            checker::verdict_with(checks, session, kinds, kind, cite, answers, receipts)
        }
        Some(kind) => Ok(kinds::judge(kinds, cite, kind, session.now)),
    }
}
