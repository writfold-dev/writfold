//! `stale [<project>|<path>] [--offline|--cached]`: which pins have moved.
use super::record_row;
use crate::emit::{Answer, More, Row};
use crate::error::Result;
use crate::index::query;
use crate::layout::project_name;
use crate::session::Session;
use crate::stale::checker::Checkers;
pub(crate) use crate::stale::cites::{CITE_COLUMNS, read_cite, target};
use crate::stale::{self, Checked, Cite, Verdict};
use crate::time;

/// Worst first: lower sorts earlier.
pub fn severity(verdict: &str) -> u8 {
    match verdict {
        "gone" => 0,
        "changed" => 1,
        "unverifiable" => 2,
        "moved" | "renamed" => 3,
        "expired" => 4,
        "marked" => 5,
        "due" => 6,
        _ => 7,
    }
}

/// The flag a non-fresh verdict prints: `moved→a-b` (with the new path
/// when the file moved), `stale` for an authored mark, else its name.
pub fn flag(verdict: &str, moved: (Option<u32>, Option<u32>, Option<String>)) -> String {
    match (verdict, moved) {
        ("moved", (Some(a), Some(b), Some(p))) => format!("moved→{p}:{a}-{b}"),
        ("moved", (Some(a), Some(b), None)) => format!("moved→{a}-{b}"),
        ("marked", _) => "stale".to_owned(),
        ("renamed", (_, _, Some(to))) => format!("renamed→{to}"),
        (other, _) => other.to_owned(),
    }
}

/// The row for one non-fresh verdict (also used for cached verdicts).
pub fn verdict_row(
    path: &str,
    line: u32,
    raw: &str,
    verdict: &str,
    head: Option<&str>,
    moved: (Option<u32>, Option<u32>, Option<String>),
) -> Row {
    let flag = flag(verdict, moved);
    let at = head.map(|h| match h.split_once(':') {
        Some((commit, named)) if commit.len() >= 12 => format!("at {} ({named})", &commit[..12]),
        _ => format!("at {h}"),
    });
    Row {
        kind: "cite",
        id: target(raw),
        status: Some(verdict.to_owned()),
        text: at.unwrap_or_default(),
        path: Some(path.to_owned()),
        line: Some(line),
        flags: vec![flag],
        ..Row::default()
    }
}

/// The path prefix a scope names: a project's directory, or a path.
fn prefix(scope: Option<&str>) -> String {
    match scope {
        Some(s) if !s.contains('/') && project_name(s).is_some() => format!("{s}/"),
        Some(s) => s.to_owned(),
        None => String::new(),
    }
}

fn load(session: &Session<'_>, scope: Option<&str>) -> Result<Vec<Cite>> {
    let prefix = prefix(scope);
    let sql = format!(
        "SELECT {CITE_COLUMNS} FROM citations \
         WHERE illustrative = 0 AND substr(path, 1, length(?1)) = ?1 ORDER BY path, ord"
    );
    let mut statement = session.conn.prepare(&sql)?;
    let found = statement
        .query_map([prefix], read_cite)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(found)
}

/// The reason or detail a verdict carries.
pub(super) fn detail(verdict: &Verdict) -> Option<String> {
    match verdict {
        Verdict::Unverifiable(reason) => Some(reason.clone()),
        Verdict::Changed { detail } | Verdict::Gone { detail } => detail.clone(),
        Verdict::Marked(mark) => Some(format!("marked stale={mark}")),
        _ => None,
    }
}

pub fn stale(
    session: &Session<'_>,
    scope: Option<&str>,
    offline: bool,
    cached: bool,
) -> Result<Answer> {
    Ok(report(session, scope, offline, (cached, &Checkers::Free))?.0)
}

/// [`stale`] for a caller that says how its checkers start (#1280).
pub fn asked(
    (session, how): (&Session<'_>, &Checkers),
    scope: Option<&str>,
    offline: bool,
    cached: bool,
) -> Result<Answer> {
    Ok(report(session, scope, offline, (cached, how))?.0)
}

/// [`stale`]'s answer with the citations it judged and the judgement
/// (this run's checker answers and the receipts read), for `--record`.
pub fn report(
    session: &Session<'_>,
    scope: Option<&str>,
    offline: bool,
    (cached, how): (bool, &Checkers),
) -> Result<(Answer, Vec<Cite>, stale::Judged)> {
    let cites = load(session, scope)?;
    let ask = (!offline && !cached).then_some(how);
    let judged = stale::judged(session, &cites, offline, ask)?;
    let checked = &judged.checked;
    let mut answer = Answer::default();
    let (mut flagged, mut unverifiable, mut absent) = (0, 0, 0);
    let mut rows = Vec::new();
    let mut recorded: Vec<&str> = Vec::new();
    if !offline && !cached {
        let unkept = |kind: &str| judged.stored.iter().any(|one| one.kind == kind);
        answer.notes.extend(super::stale_save::save(
            session,
            (&cites, checked),
            &unkept,
        )?);
        let lines = super::stale_save::unkept_lines(session, &cites, &judged)?;
        answer.notes.extend(lines);
    }
    for (cite, checked) in cites.iter().zip(checked) {
        let name = checked.verdict.name();
        if let Some(r) = &checked.recorded {
            recorded.push(&r.checked_at);
        }
        match &checked.verdict {
            Verdict::Fresh => continue,
            Verdict::Unverifiable(reason) => {
                unverifiable += 1;
                absent += usize::from(reason.starts_with("checker-absent"));
            }
            _ => flagged += 1,
        }
        rows.push(crate::revision::extend(
            session,
            cite,
            name,
            cite_row(cite, checked, name),
        )?);
    }
    let assets = super::stale_assets::report(session, scope)?;
    flagged += assets.past;
    unverifiable += assets.unverifiable;
    rows.extend(assets.rows);
    let regressions = regressions(session)?;
    flagged += regressions.len();
    rows.extend(regressions);
    answer.rows = rows;
    answer.counts = vec![
        ("checked", cites.len()),
        ("stale", flagged),
        ("unverifiable", unverifiable),
    ];
    answer
        .notes
        .extend(judged.asked.iter().map(ToString::to_string));
    answer.notes.extend(judged.receipts.notes.iter().cloned());
    if let Some(note) = recorded_note(&mut recorded) {
        answer.counts.push(("recorded", recorded.len()));
        answer.notes.push(note);
    }
    if absent > 0 {
        answer.counts.push(("checker-absent", absent));
        answer
            .notes
            .extend(stale::checker::absent_notes(&session.ws.root));
    }
    answer
        .notes
        .extend(super::stale_fresh::note(&cites, checked, offline));
    answer.notes.extend(never_note(session, &cites)?);
    stale::unscanned::report(session, &prefix(scope), &mut answer)?;
    mode_notes(&mut answer, offline, cached);
    Ok((answer, cites, judged))
}

/// The notes saying what `--cached` and `--offline` leave out.
fn mode_notes(answer: &mut Answer, offline: bool, cached: bool) {
    if cached {
        answer.notes.push(
            "cached: no checker was started; a checked kind shows the verdict the last kb stale cached".into(),
        );
    }
    if offline {
        answer
            .notes
            .push("offline: only authored stale marks, due TTLs and expired checker verdicts are reported".into());
    }
}

/// The row of one citation that is not fresh.
fn cite_row(cite: &Cite, checked: &Checked, name: &str) -> Row {
    let moved = match &checked.verdict {
        Verdict::Moved { path, first, last } => (Some(*first), Some(*last), path.clone()),
        Verdict::Renamed { to } => (None, None, Some(to.clone())),
        _ => (None, None, None),
    };
    let head = Some(checked.head.as_str());
    let mut row = verdict_row(&cite.path, cite.line, &cite.raw, name, head, moved);
    if let Some(r) = &checked.recorded {
        label(&mut row, r);
    }
    if let Some(detail) = detail(&checked.verdict) {
        row.text = if row.text.is_empty() {
            detail
        } else {
            format!("{} {detail}", row.text)
        };
    }
    let token = serde_json::json!({"kind": cite.kind, "fields": cite.sent_fields()});
    row.extra.push(("token", token));
    row
}

/// Label a row whose verdict was read from a check receipt: when it was
/// checked, the `recorded` flag, and a `check:` line naming the receipt.
pub(crate) fn label(row: &mut Row, r: &stale::Recorded) {
    row.text = format!("{} recorded {}", row.text, r.checked_at);
    row.flags.push("recorded".into());
    let version = r.version.as_deref().map(|v| format!(" {v}"));
    row.more.push(More {
        label: "check",
        text: format!(
            "recorded {} by {}{}",
            r.checked_at,
            r.checker,
            version.unwrap_or_default()
        ),
        path: Some(r.path.clone()),
        line: Some(1),
        ..More::default()
    });
}

/// The note dating the verdicts read from check receipts, if any.
fn recorded_note(dates: &mut [&str]) -> Option<String> {
    dates.sort_unstable();
    let (first, last) = (dates.first()?, dates.last()?);
    let when = match first == last {
        true => format!("at {first}"),
        false => format!("between {first} and {last}"),
    };
    Some(format!(
        "{} verdicts were read from check receipts: checked elsewhere, {when}; no checker was started for them",
        dates.len()
    ))
}

/// The note naming undeclared kinds whose tokens without `ttl=` never
/// expire, with their counts. Verdicts are unchanged.
fn never_note(session: &Session<'_>, cites: &[Cite]) -> Result<Option<String>> {
    let never = stale::kinds::never_expiring(&stale::kinds::read(&session.ws.root)?, cites);
    if never.is_empty() {
        return Ok(None);
    }
    let listed: Vec<String> = never.iter().map(|(k, n)| format!("{k} ({n})")).collect();
    Ok(Some(format!(
        "undeclared kinds whose tokens lack ttl= never expire: {}; a {}/<kind>.toml with default_ttl ages them",
        listed.join(", "),
        stale::kinds::DIR
    )))
}

/// Investigations opened after a signature they cite was marked fixed.
fn regressions(session: &Session<'_>) -> Result<Vec<Row>> {
    let mut rows = Vec::new();
    let signatures = query::records(
        &session.conn,
        "kind = 'signature' AND status = 'fixed' ORDER BY id",
        &[],
    )?;
    for signature in signatures {
        let Some(fixed) = signature.field("fixed_at").and_then(|f| time::parse(&f)) else {
            continue;
        };
        for edge in query::edges(&session.conn, &signature.id, false)? {
            if edge.origin != "field" {
                continue;
            }
            let Some(inv) =
                query::record(&session.conn, &edge.src)?.filter(|r| r.kind == "investigation")
            else {
                continue;
            };
            if inv
                .created
                .as_deref()
                .and_then(time::parse)
                .is_some_and(|opened| opened > fixed)
            {
                let mut row = record_row(session, &inv);
                row.text = format!("opened after {} was marked fixed", signature.id);
                row.flags.push("regression".into());
                rows.push(row);
            }
        }
    }
    Ok(rows)
}
