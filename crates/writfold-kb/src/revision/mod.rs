//! Record revisions and replacement (#256, RFC 2026-12-03-record-revisions).
//!
//! A `kind=record` or `kind=proposal` citation may carry `blob=`, the Git
//! blob of the record's file it read: the premise pin of #257, written in
//! a token. `stale` then says whether the record moved since, with the
//! verdict words it already has ([`pinned`]), and the readers add what a
//! reader needs to tell state from currency and to find the text that was
//! read ([`lines`]): the record's state now and whether the reading is
//! current, the route to the cited revision (`--at COMMIT`), and the
//! successor of a replaced record ([`chain`]).
//!
//! The decisions are proved kernels ([`writfold_core::pin::revision`],
//! [`writfold_core::revision`]); resolving the record, hashing its file
//! and finding a commit that holds the cited blob are IO, tested here. A
//! citation without `blob=` reads exactly as before.
pub mod chain;

use crate::emit::{More, Row};
use crate::error::Result;
use crate::index::query::{self, Rec};
use crate::session::Session;
use crate::stale::{Cite, Verdict};
use crate::workspace::{CANCELLED, budgets};
use serde_json::json;
use writfold_core::guard::Fact;
use writfold_core::pin::Pin;
use writfold_core::revision::{Old, Successor};
use writfold_core::verdict::Verdict as K;
use writfold_runtime::git::gate_hash_paths;
use writfold_runtime::git::start::Programs;

/// The blob ID of each KB-relative file in the work tree; `None` for one
/// that is not a file, or when Git cannot hash them.
pub(crate) fn blobs(session: &Session<'_>, paths: &[String]) -> Vec<Option<String>> {
    let mut out = vec![None; paths.len()];
    let (Some(git), Some(repo)) = (&session.git, &session.ws.repo) else {
        return out;
    };
    // --stdin-paths cannot represent a line break. Keep that one file
    // unreadable without losing the other pins in the same batch (#377).
    let here: Vec<usize> = (0..paths.len())
        .filter(|i| !paths[*i].contains('\n') && session.ws.root.join(&paths[*i]).is_file())
        .collect();
    let named: Vec<String> = here
        .iter()
        .map(|i| format!("{}{}", repo.prefix, paths[*i]))
        .collect();
    let Ok(budgets) = budgets() else {
        return out;
    };
    let hashed = gate_hash_paths(
        git,
        &repo.git_dir,
        &repo.work_tree,
        Programs::Off,
        &named,
        budgets,
        &CANCELLED,
    );
    if let Ok(ids) = hashed {
        for (i, id) in here.into_iter().zip(ids) {
            out[i] = Some(id);
        }
    }
    out
}

/// The cited revision, when the token pins one: `blob=`, lower-cased.
fn cited_blob(cite: &Cite) -> Option<String> {
    let kind = cite.kind.as_deref()?;
    if !matches!(kind, "record" | "proposal") {
        return None;
    }
    cite.blob
        .as_deref()
        .filter(|b| !b.is_empty())
        .map(str::to_ascii_lowercase)
}

/// The pin of the cited revision against the record's file at `path` now.
fn pin_at(session: &Session<'_>, blob: &str, path: &str) -> (Pin, Option<String>) {
    let present = blobs(session, &[path.to_owned()])
        .into_iter()
        .next()
        .flatten();
    let pin = writfold_core::pin::revision(blob.as_bytes(), present.as_deref().map(str::as_bytes));
    (pin, present)
}

fn short(id: &str) -> &str {
    id.get(..8).unwrap_or(id)
}

/// The verdict of a record or proposal citation that pins a revision:
/// `unpinned` is the state comparison's verdict, `found` the record's
/// status and file (`None` when it is gone). The state still decides away
/// from the cited state; at it, the pin does ([`writfold_core::revision::cited`]).
/// Without `blob=`, `unpinned` unchanged.
pub(crate) fn pinned(
    session: &Session<'_>,
    cite: &Cite,
    found: Option<(Option<&str>, &str)>,
    unpinned: Verdict,
) -> Verdict {
    let (Some(blob), Some((status, path))) = (cited_blob(cite), found) else {
        return unpinned;
    };
    let state = Some(status.map(|now| cite.state.as_deref().is_none_or(|c| c == now)));
    let (pin, present) = pin_at(session, &blob, path);
    let said = writfold_core::revision::cited(state, pin);
    if said == crate::stale::kernel(&unpinned) {
        return unpinned;
    }
    match said {
        K::Fresh => Verdict::Fresh,
        K::Changed => Verdict::Changed {
            detail: Some(format!(
                "revision {} → {}",
                short(&blob),
                short(present.as_deref().unwrap_or("?"))
            )),
        },
        _ => Verdict::Unverifiable(format!(
            "the present revision of {path} cannot be read here"
        )),
    }
}

/// The record a citation names: by `path=` for `kind=record`, by `id=` for
/// `kind=proposal`.
fn cited_record(session: &Session<'_>, cite: &Cite) -> Result<Option<Rec>> {
    match cite.kind.as_deref() {
        Some("record") => {
            let Some(path) = cite.cpath.as_deref() else {
                return Ok(None);
            };
            let found = query::records(&session.conn, "path = ?1 ORDER BY id LIMIT 1", &[&path])?;
            Ok(found.into_iter().next())
        }
        Some("proposal") => match cite.field("id") {
            Some(id) => query::record(&session.conn, &format!("proposal/{id}")),
            None => Ok(None),
        },
        _ => Ok(None),
    }
}

/// A shown verdict's name as the kernel's word; one never checked is
/// unverifiable.
pub(crate) fn named(verdict: &str) -> K {
    match verdict {
        "fresh" => K::Fresh,
        "moved" => K::Moved,
        "renamed" => K::Renamed,
        "changed" => K::Changed,
        "gone" => K::Gone,
        "expired" => K::Expired,
        "marked" => K::Marked,
        "due" => K::Due,
        _ => K::Unverifiable,
    }
}

/// The lines a pinned record citation adds below its verdict (`verdict`,
/// by name): `record:` (its state now, and `current`), `old:` (where the
/// cited revision is read when it is not the present one) and `successor:`
/// (a replaced record's). None for any other citation, or in an `--at`
/// answer, which shows no verdict.
pub(crate) fn lines(session: &Session<'_>, cite: &Cite, verdict: &str) -> Result<Vec<More>> {
    let Some(blob) = cited_blob(cite).filter(|_| session.at.is_none()) else {
        return Ok(Vec::new());
    };
    let Some(rec) = cited_record(session, cite)? else {
        return Ok(Vec::new());
    };
    let current = writfold_core::revision::current(named(verdict));
    let mut out = vec![record_line(&rec, current)];
    if current != Fact::Met {
        let (pin, _) = pin_at(session, &blob, &rec.path);
        out.extend(old_line(session, &rec, &blob, pin));
    }
    if rec.status.as_deref() == Some("superseded") {
        let chain = chain::walk(session, rec)?;
        out.extend(successor_line(&chain));
    }
    Ok(out)
}

/// [`lines`] appended to a `stale` row.
pub(crate) fn extend(
    session: &Session<'_>,
    cite: &Cite,
    verdict: &str,
    mut row: Row,
) -> Result<Row> {
    row.more.extend(lines(session, cite, verdict)?);
    Ok(row)
}

/// `record: ID [STATE]`, flagged `stale` when the reading no longer holds
/// and `unknown` when that cannot be told; in JSON `status` is the state
/// and `current` is `yes`, `no` or `unknown`.
fn record_line(rec: &Rec, current: Fact) -> More {
    let state = rec.status.clone().unwrap_or_else(|| "no-status".into());
    let (word, flags) = match current {
        Fact::Met => ("yes", Vec::new()),
        Fact::Unmet => ("no", vec!["stale".to_owned()]),
        Fact::Unknown => ("unknown", vec!["unknown".to_owned()]),
    };
    More {
        label: "record",
        text: format!("{} [{state}]", rec.id),
        path: Some(rec.path.clone()),
        line: Some(rec.line),
        flags,
        status: Some(state),
        extra: vec![("current", json!(word))],
    }
}

/// The commit of this clone that holds `blob` at the record's path.
fn holding(session: &Session<'_>, rec: &Rec, blob: &str) -> Option<String> {
    let (git, repo) = (session.git.as_ref()?, session.ws.repo.as_ref()?);
    let path = format!("{}{}", repo.prefix, rec.path);
    let found = writfold_runtime::git::kb_revision_commit(
        git,
        repo.reads(),
        &path,
        blob,
        budgets().ok()?,
        &CANCELLED,
    );
    found.ok().flatten()
}

/// `old:` the route to the cited revision ([`writfold_core::revision::old`]):
/// nothing when the record's file holds it now; a commit and the `--at`
/// answer that reads it; or `[unresolved]`, never the successor's text.
fn old_line(session: &Session<'_>, rec: &Rec, blob: &str, pin: Pin) -> Option<More> {
    let commit = match pin {
        Pin::Held => None,
        Pin::Moved | Pin::Aged | Pin::Unreadable => holding(session, rec, blob),
    };
    let (text, status) = match (writfold_core::revision::old(pin, commit.is_some()), &commit) {
        (Old::Here, _) => return None,
        (Old::Earlier, Some(c)) => (
            format!(
                "{} at {}: writfold kb status {} --at {}",
                short(blob),
                c.get(..12).unwrap_or(c),
                rec.id,
                c.get(..12).unwrap_or(c)
            ),
            "earlier",
        ),
        (Old::Earlier | Old::Unresolved, _) => (
            format!(
                "{} [unresolved]: no commit of this clone holds it at {}",
                short(blob),
                rec.path
            ),
            "unresolved",
        ),
    };
    let mut extra = vec![("blob", json!(blob))];
    if let Some(c) = commit {
        extra.push(("commit", json!(c)));
    }
    Some(More {
        label: "old",
        text,
        status: Some(status.into()),
        extra,
        ..More::default()
    })
}

/// `successor: ID [STATE]` of a replaced record, or `successor: unknown`
/// with why when its chain tells none.
fn successor_line(chain: &chain::Chain) -> Option<More> {
    match chain.told {
        Successor::Itself => None,
        Successor::Told => Some(More {
            label: "successor",
            text: format!(
                "{} [{}]",
                chain.last.id,
                chain.last.status.clone().unwrap_or_default()
            ),
            path: Some(chain.last.path.clone()),
            line: Some(chain.last.line),
            ..More::default()
        }),
        Successor::Unknown => Some(More {
            label: "successor",
            text: format!("unknown: {}", chain.why.clone().unwrap_or_default()),
            flags: vec!["successor-unknown".into()],
            ..More::default()
        }),
    }
}
