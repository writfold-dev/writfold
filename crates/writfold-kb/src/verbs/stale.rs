//! `stale [<project>|<path>] [--offline|--cached]`: which pins have moved.
use super::record_row;
use crate::emit::{Answer, More, Row};
use crate::error::Result;
use crate::index::query;
use crate::layout::project_name;
use crate::parse::cite::tokens;
use crate::session::Session;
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

/// A stable name for what a citation points at.
pub(crate) fn target(raw: &str) -> String {
    let Some(cite) = tokens(raw)
        .into_iter()
        .next()
        .filter(|c| c.malformed.is_none())
    else {
        let compact: String = raw.chars().take(60).collect();
        return compact;
    };
    let kind = cite.kind.clone().unwrap_or_else(|| "?".into());
    if kind == "code" || cite.repo.is_some() {
        let range = match (cite.first, cite.last) {
            (Some(a), Some(b)) => format!(":{a}-{b}"),
            _ => String::new(),
        };
        return format!(
            "code:{}:{}{range}",
            cite.repo.unwrap_or_default(),
            cite.path.unwrap_or_default()
        );
    }
    let fields: serde_json::Value = serde_json::from_str(&cite.fields).unwrap_or_default();
    let key = ["id", "path", "ref", "url", "q", "rev"]
        .iter()
        .find_map(|k| fields.get(*k).and_then(|v| v.as_str()).map(str::to_owned));
    format!("{kind}:{}", key.unwrap_or_default())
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

/// The `citations` columns [`read_cite`] reads, in order.
pub(crate) const CITE_COLUMNS: &str = "path, ord, line, kind, repo, rev, cpath, l_first, l_last, \
     blob, span, seen, ttl, state, marked, malformed, fields, raw";

/// One `citations` row (selected as [`CITE_COLUMNS`]) as a citation.
pub(crate) fn read_cite(r: &rusqlite::Row<'_>) -> rusqlite::Result<Cite> {
    Ok(Cite {
        path: r.get(0)?,
        ord: r.get(1)?,
        line: r.get(2)?,
        kind: r.get(3)?,
        repo: r.get(4)?,
        rev: r.get(5)?,
        cpath: r.get(6)?,
        first: r.get(7)?,
        last: r.get(8)?,
        blob: r.get(9)?,
        span: r.get(10)?,
        seen: r.get(11)?,
        ttl: r.get(12)?,
        state: r.get(13)?,
        marked: r.get(14)?,
        malformed: r.get(15)?,
        fields: r.get(16)?,
        raw: r.get(17)?,
    })
}

/// The reason or detail a verdict carries.
fn detail(verdict: &Verdict) -> Option<String> {
    match verdict {
        Verdict::Unverifiable(reason) => Some(reason.clone()),
        Verdict::Changed { detail } | Verdict::Gone { detail } => detail.clone(),
        Verdict::Marked(mark) => Some(format!("marked stale={mark}")),
        _ => None,
    }
}

fn remember(session: &Session<'_>, cite: &Cite, checked: &Checked) -> Result<()> {
    let (first, last, path) = match &checked.verdict {
        Verdict::Moved { path, first, last } => (Some(*first), Some(*last), path.clone()),
        Verdict::Renamed { to } => (None, None, Some(to.clone())),
        _ => (None, None, None),
    };
    session
        .conn
        .prepare_cached(
            "INSERT OR REPLACE INTO cite_checks VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        )?
        .execute((
            &cite.path,
            &cite.ord,
            &checked.head,
            &checked.verdict.name(),
            &first,
            &last,
            &path,
            &detail(&checked.verdict),
            &time::stamp(session.now),
        ))?;
    Ok(())
}

pub fn stale(
    session: &Session<'_>,
    scope: Option<&str>,
    offline: bool,
    cached: bool,
) -> Result<Answer> {
    Ok(report(session, scope, offline, cached)?.0)
}

/// [`stale`]'s answer with the citations it judged and the judgement
/// (this run's checker answers and the receipts read), for `--record`.
pub fn report(
    session: &Session<'_>,
    scope: Option<&str>,
    offline: bool,
    cached: bool,
) -> Result<(Answer, Vec<Cite>, stale::Judged)> {
    let cites = load(session, scope)?;
    let judged = stale::judged(session, &cites, offline, !offline && !cached)?;
    let checked = &judged.checked;
    let mut answer = Answer::default();
    let (mut flagged, mut unverifiable, mut absent) = (0, 0, 0);
    let mut rows = Vec::new();
    let mut recorded: Vec<&str> = Vec::new();
    for (cite, checked) in cites.iter().zip(checked) {
        // A verdict read from a check receipt is never cached here: that
        // would stamp it with this machine's time and restart its lifetime.
        if !offline && !cached && checked.recorded.is_none() {
            remember(session, cite, checked)?;
        }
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
    let ttl = past_ttl(session, scope)?;
    flagged += ttl.len();
    rows.extend(ttl);
    let regressions = regressions(session)?;
    flagged += regressions.len();
    rows.extend(regressions);
    answer.rows = rows;
    answer.counts = vec![
        ("checked", cites.len()),
        ("stale", flagged),
        ("unverifiable", unverifiable),
    ];
    answer.notes.extend(judged.receipts.notes.iter().cloned());
    if let Some(note) = recorded_note(&mut recorded) {
        answer.counts.push(("recorded", recorded.len()));
        answer.notes.push(note);
    }
    if absent > 0 {
        answer.counts.push(("checker-absent", absent));
        answer.notes.push(
            "a checked kind's checker is not on PATH; `writfold kb checker list` names it".into(),
        );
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

/// Assets whose `verified_at + ttl` has passed.
fn past_ttl(session: &Session<'_>, scope: Option<&str>) -> Result<Vec<Row>> {
    let assets = query::records(&session.conn, "kind = 'asset' ORDER BY id", &[])?;
    let project = scope.filter(|s| !s.contains('/'));
    Ok(assets
        .iter()
        .filter(|rec| project.is_none_or(|p| rec.list("projects").iter().any(|q| q == p)))
        .filter(|rec| {
            rec.field("verified_at")
                .and_then(|v| time::expired(&v, rec.field("ttl").as_deref(), session.now))
                == Some(true)
        })
        .map(|rec| {
            let mut row = record_row(session, rec);
            row.text = format!(
                "verified_at {} ttl {}",
                rec.field("verified_at").unwrap_or_default(),
                rec.field("ttl").unwrap_or_default()
            );
            row
        })
        .collect())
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
