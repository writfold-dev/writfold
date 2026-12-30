//! `why <id|text>`: why did we decide X.
use super::{BOUNDARY, decision, decision_source, record_row, unknown};
use crate::emit::Answers as _;
use crate::emit::{Answer, More, Row};
use crate::error::Result;
use crate::index::query::{self, Rec, Resolved};
use crate::session::Session;
use std::collections::BTreeSet;

/// Rationale section names tried in order when none are configured.
pub const RATIONALE: [&str; 6] = [
    "Decision",
    "Rationale",
    "Why",
    "Why general / justification",
    "Context",
    "Proposed change",
];

fn rank(status: Option<&str>) -> u8 {
    match status {
        Some("accepted" | "applied" | "verified") => 0,
        Some("landing") => 1,
        Some("proposed") => 2,
        Some("draft" | "deferred") => 3,
        _ => 4,
    }
}

pub(super) fn live_in(session: &Session<'_>, rec: &Rec) -> bool {
    if rec.kind != "decision" || rank(rec.status.as_deref()) > 1 {
        return false;
    }
    if rec.status.as_deref() == Some("accepted") {
        return acceptance_in(session, rec) != crate::author::keeping::Acceptance::Unwitnessed;
    }
    true
}

/// Judge a decision's `status: accepted` under Law W at the session's snapshot (#1847).
pub(super) fn acceptance_in(
    session: &Session<'_>,
    rec: &Rec,
) -> crate::author::keeping::Acceptance {
    if rec.kind != "decision" || rec.status.as_deref() != Some("accepted") {
        return crate::author::keeping::Acceptance::Other;
    }
    let policy = crate::author::policy::kb_policy(&session.ws.root);
    let kept = crate::author::keeping::read(&session.ws.root)
        .map(|k| k.kernel_entries())
        .unwrap_or_default();
    let Some(text) = session.text(&rec.path) else {
        return crate::author::keeping::Acceptance::Unwitnessed;
    };
    crate::author::keeping::judge_bytes(
        &policy,
        &kept,
        &rec.id,
        rec.status.as_deref(),
        text.as_bytes(),
    )
}

/// Human note for a kept or unwitnessed `status: accepted` decision (#1847).
pub(super) fn acceptance_note(session: &Session<'_>, rec: &Rec) -> Option<More> {
    match acceptance_in(session, rec) {
        crate::author::keeping::Acceptance::Kept => Some(More {
            label: "accepted",
            text: "from before authorship was recorded".into(),
            ..More::default()
        }),
        crate::author::keeping::Acceptance::Unwitnessed => Some(More {
            label: "accepted",
            text: "nobody vouches for it (accepted_from @.writfold/kb.toml to change it)".into(),
            ..More::default()
        }),
        crate::author::keeping::Acceptance::Counted | crate::author::keeping::Acceptance::Other => {
            None
        }
    }
}

/// Candidate decisions: an exact target, then title, ID or `target` text,
/// then full-text matches.
fn candidates(session: &Session<'_>, text: &str) -> Result<Vec<Rec>> {
    if let Resolved::One(rec) = query::resolve(&session.conn, text)?
        && rec.kind == "decision"
    {
        return Ok(vec![*rec]);
    }
    let lowered = text.to_lowercase();
    let mut found = query::records(
        &session.conn,
        "kind = 'decision' AND (instr(lower(id), ?1) > 0 OR instr(lower(coalesce(title, '')), ?1) > 0 \
         OR instr(lower(coalesce(json_extract(extra, '$.target'), '')), ?1) > 0) ORDER BY id",
        &[&lowered],
    )?;
    for (id, _, _) in query::nearest(&session.conn, text, 10, &["decision"])? {
        found.extend(query::record(&session.conn, &id)?);
    }
    let mut seen = BTreeSet::new();
    found.retain(|rec| seen.insert(rec.id.clone()));
    Ok(found)
}

/// Follow `superseded_by` to the live record ([`crate::revision::chain`]);
/// returns it, the records left behind, and whether the chain told it.
pub(crate) fn follow(session: &Session<'_>, rec: Rec) -> Result<(Rec, Vec<String>, bool)> {
    let chain = crate::revision::chain::walk(session, rec)?;
    let told = chain.told != writfold_core::revision::Successor::Unknown;
    Ok((chain.last, chain.passed, told))
}

pub fn why(session: &Session<'_>, text: &str, sections: &[String]) -> Result<Answer> {
    session.pinned_answer(|| read(session, text, sections))
}

/// `why <id|text|PATH:LINE>` (#1405): routes `PATH:LINE` to the line-provenance
/// join (`why_line::answer`), and everything else to [`why`].
pub fn why_at(
    session: &Session<'_>,
    cwd: &std::path::Path,
    text: &str,
    sections: &[String],
) -> Result<Answer> {
    if let Some((path, line)) = writfold_records::provenance::parse_path_line(text) {
        return session.pinned_answer(|| super::why_line::answer(session, cwd, path, line));
    }
    why(session, text, sections)
}

fn read(session: &Session<'_>, text: &str, sections: &[String]) -> Result<Answer> {
    let mut answer = Answer::default();
    let mut answered = BTreeSet::new();
    let mut others = Vec::new();
    let mut untold = Vec::new();
    let mut found: Vec<(Rec, Vec<String>)> = Vec::new();
    for rec in candidates(session, text)? {
        let (rec, chain, told) = follow(session, rec)?;
        let live = told && live_in(session, &rec);
        if live && answered.insert(rec.id.clone()) {
            found.push((rec, chain));
        } else if !live && !others.iter().any(|o: &Rec| o.id == rec.id) {
            if !told {
                untold.push(rec.id.clone());
            }
            others.push(rec);
        }
    }
    found.sort_by(|(a, _), (b, _)| {
        (
            rank(a.status.as_deref()),
            std::cmp::Reverse(a.updated.clone()),
            &a.id,
        )
            .cmp(&(
                rank(b.status.as_deref()),
                std::cmp::Reverse(b.updated.clone()),
                &b.id,
            ))
    });
    live_rows(session, &found, sections, &mut answer)?;
    super::disputes::attach(session, &mut answer);
    if found.is_empty() {
        if others.is_empty() {
            answer = unknown(session, "no-accepted-decision", text, &[])?;
        } else {
            answer.unknown = Some("no-accepted-decision");
            answer.notes.push(BOUNDARY.to_owned());
        }
        for rec in &others {
            let mut row = record_row(session, rec);
            let label = match rank(rec.status.as_deref()) {
                2 | 3 => "draft".to_owned(),
                _ => rec.status.clone().unwrap_or_else(|| "no-status".into()),
            };
            if !row.flags.iter().any(|f| f.starts_with("superseded")) {
                row.flags.push(label);
            }
            if untold.contains(&rec.id) {
                row.flags.push("successor-unknown".into());
            }
            if let Some(note) = acceptance_note(session, rec) {
                row.more.push(note);
            }
            answer.rows.push(row);
        }
    }
    let topic = found
        .first()
        .and_then(|(rec, _)| rec.title.clone())
        .unwrap_or_else(|| text.to_owned());
    secondary(session, &topic, &mut answer)?;
    Ok(answer)
}

fn live_rows(
    session: &Session<'_>,
    found: &[(Rec, Vec<String>)],
    sections: &[String],
    answer: &mut Answer,
) -> Result<()> {
    let limit = super::impact::work();
    let mut room = limit;
    for (index, (rec, chain)) in found.iter().enumerate() {
        let source = if index < limit {
            decision_source::read(session, rec)
        } else {
            Err(decision_source::Gap::Limit)
        };
        let mut row = decision_row(session, rec, chain, sections, source.as_deref().ok())?;
        row.more.push(decision::acceptance(rec, &source, answer));
        if let Some(note) = acceptance_note(session, rec) {
            row.more.push(note);
        }
        decision::why(session, rec, source.is_ok(), &mut room, &mut row, answer)?;
        answer.rows.push(row);
    }
    Ok(())
}

fn decision_row(
    session: &Session<'_>,
    rec: &Rec,
    chain: &[String],
    sections: &[String],
    source: Option<&str>,
) -> Result<Row> {
    let mut row = record_row(session, rec);
    let decided = rec
        .field("decided_by")
        .unwrap_or_else(|| "unrecorded".into());
    let when = rec
        .updated
        .clone()
        .or(rec.created.clone())
        .unwrap_or_else(|| "undated".into());
    let line = source.map(|text| crate::parse::field_line(text, "decided_by"));
    row.more.push(More {
        extra: Vec::new(),
        status: None,
        label: "decided",
        text: format!("by {decided} on {when}"),
        path: Some(rec.path.clone()),
        line,
        flags: Vec::new(),
    });
    for old in chain {
        row.more.push(More {
            label: "via",
            text: format!("supersedes {old}"),
            ..More::default()
        });
    }
    if let Some(text) = source {
        row.more.extend(rationale_in(session, rec, sections, text)?);
        row.more.extend(super::tracker::lines(session, rec)?);
    }
    Ok(row)
}

/// `why:` lines: the first configured rationale section present, its first
/// paragraph (up to three lines); else the summary.
pub(crate) fn rationale(session: &Session<'_>, rec: &Rec, names: &[String]) -> Result<Vec<More>> {
    rationale_in(
        session,
        rec,
        names,
        &session.text(&rec.path).unwrap_or_default(),
    )
}

fn rationale_in(
    session: &Session<'_>,
    rec: &Rec,
    names: &[String],
    source: &str,
) -> Result<Vec<More>> {
    let mut statement = session.conn.prepare_cached(
        "SELECT name, line_first, line_last FROM sections WHERE path = ?1 ORDER BY ord",
    )?;
    let found = statement
        .query_map([&rec.path], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, u32>(1)?,
                r.get::<_, u32>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let defaults: Vec<String> = RATIONALE.iter().map(|s| (*s).to_owned()).collect();
    let names = if names.is_empty() { &defaults } else { names };
    let section = names
        .iter()
        .find_map(|name| found.iter().find(|(n, _, _)| n.eq_ignore_ascii_case(name)));
    let mut out = Vec::new();
    if let Some((_, first, last)) = section {
        let mut started = false;
        let lines = source
            .lines()
            .skip(usize::try_from(*first).unwrap_or(usize::MAX))
            .take(usize::try_from(last.saturating_sub(*first)).unwrap_or(0));
        for (offset, text) in lines.enumerate() {
            let text = text.trim().to_owned();
            if text.is_empty() {
                if started { break } else { continue }
            }
            started = true;
            let line = first + 1 + u32::try_from(offset).unwrap_or(0);
            out.push(More {
                extra: Vec::new(),
                status: None,
                label: "why",
                text,
                path: Some(rec.path.clone()),
                line: Some(line),
                flags: Vec::new(),
            });
            if out.len() == 3 {
                break;
            }
        }
    }
    if out.is_empty()
        && let Some(summary) = &rec.summary
    {
        out.push(More {
            extra: Vec::new(),
            status: None,
            label: "why",
            text: summary.clone(),
            path: Some(rec.path.clone()),
            line: None,
            flags: Vec::new(),
        });
    }
    Ok(out)
}

/// Concluded investigations and finished ticket records on the same text.
fn secondary(session: &Session<'_>, text: &str, answer: &mut Answer) -> Result<()> {
    for (id, _, _) in query::nearest(&session.conn, text, 6, &["investigation", "ticket"])? {
        let Some(rec) = query::record(&session.conn, &id)? else {
            continue;
        };
        let done = matches!(rec.status.as_deref(), Some("concluded" | "done"));
        if !done {
            continue;
        }
        let mut row = record_row(session, &rec);
        row.section = Some("secondary");
        if let Some(outcome) = outcome(session, &rec)? {
            row.more.push(outcome);
        }
        answer.rows.push(row);
    }
    Ok(())
}

fn outcome(session: &Session<'_>, rec: &Rec) -> Result<Option<More>> {
    let found: Option<(u32, u32)> = rusqlite::OptionalExtension::optional(session.conn.query_row(
        "SELECT line_first, line_last FROM sections WHERE path = ?1 AND name IN ('Outcome', 'Conclusion') ORDER BY ord LIMIT 1",
        [&rec.path],
        |r| Ok((r.get(0)?, r.get(1)?)),
    ))?;
    let Some((first, last)) = found else {
        return Ok(None);
    };
    let lines = session.lines(&rec.path, first + 1, last);
    Ok(lines
        .iter()
        .enumerate()
        .find(|(_, l)| !l.trim().is_empty())
        .map(|(offset, text)| More {
            extra: Vec::new(),
            status: None,
            label: "outcome",
            text: text.trim().to_owned(),
            path: Some(rec.path.clone()),
            line: Some(first + 1 + u32::try_from(offset).unwrap_or(0)),
            flags: Vec::new(),
        }))
}
