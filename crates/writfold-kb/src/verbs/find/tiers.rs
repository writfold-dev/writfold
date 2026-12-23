//! The tiers that fill the rows, and the listing with no text.
use super::*;

/// The `text`, `substring`, `typo` and `text-any` tiers, in that order;
/// none runs once the rows are full, since none of its hits could be shown.
pub(super) fn text_tiers(
    session: &Session<'_>,
    text: &str,
    found: &mut Found<'_, '_>,
) -> Result<()> {
    let words: Vec<String> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 2)
        .map(str::to_lowercase)
        .collect();
    let any_word = |line: &str| words.iter().any(|w| contains(line, w));
    if found.full() {
        return Ok(());
    }
    for (hit, line) in search::ranked(&session.conn, text, true, LIMIT)? {
        let more = matched(session, "text", &hit.path, line, &any_word);
        found.add(&hit.id, "text", more)?;
    }
    if found.full() {
        return Ok(());
    }
    for hit in search::substring(&session.conn, text, LIMIT)? {
        let more = snippet(session, "substring", &hit.path, &|line| {
            contains(line, text)
        });
        found.add(&hit.id, "substring", more)?;
    }
    if found.full() {
        return Ok(());
    }
    for (hit, d, _, matched) in search::typo(&session.conn, text, LIMIT)? {
        found.add(&hit.id, "typo", tier_only(&format!("typo d={d} {matched}")))?;
    }
    if words.len() > 1 && !found.full() {
        for (hit, line) in search::ranked(&session.conn, text, false, LIMIT)? {
            let more = matched(session, "text-any", &hit.path, line, &any_word);
            found.add(&hit.id, "text-any", more)?;
        }
    }
    Ok(())
}

/// The `normalized`, `prefix` and `heading` tiers, in that order; each
/// `match:` line names the form that matched.
pub(super) fn name_tiers(
    session: &Session<'_>,
    forms: &[names::Form],
    text: &str,
    found: &mut Found<'_, '_>,
) -> Result<()> {
    let normalized = names::normalized(forms, text).into_iter().map(|named| {
        let more = tier_only(&format!("normalized {}", named.form));
        (named.id, "normalized", more)
    });
    found.tier(normalized.collect())?;
    let prefixed = names::prefixed(forms, text).into_iter().map(|named| {
        let more = tier_only(&format!("prefix {}", named.form));
        (named.id, "prefix", more)
    });
    found.tier(prefixed.collect())?;
    if found.full() {
        return Ok(());
    }
    for named in names::headings(&session.conn, text)? {
        let more = More {
            path: named.path,
            line: named.line,
            ..tier_only(&format!("heading {}", named.form))
        };
        found.add(&named.id, "heading", more)?;
    }
    Ok(())
}

/// Every record of the filter's kinds, in ID order, each once; no cap, the
/// budget pages the answer.
pub(super) fn listed(session: &Session<'_>, filter: &Filter) -> Result<Answer> {
    let mut ids = BTreeSet::new();
    for kind in &filter.kinds {
        for rec in query::records(&session.conn, "kind = ?1", &[kind as &dyn rusqlite::ToSql])? {
            ids.insert(rec.id);
        }
    }
    let mut found = Found::new(session, filter, usize::MAX);
    for id in &ids {
        found.add(id, "listed", tier_only("listed"))?;
    }
    let mut answer = Answer {
        rows: found.rows()?,
        ..Answer::default()
    };
    if answer.rows.is_empty() {
        answer.unknown = Some("no-record");
        answer.notes.push(BOUNDARY.to_owned());
    }
    Ok(answer)
}

/// Whether one signature pattern matches: `re:<expression>` (bounded,
/// case-insensitive) or a case-insensitive substring. An expression that
/// does not compile matches nothing.
fn matches(pattern: &str, text: &str) -> bool {
    match pattern.strip_prefix("re:") {
        Some(expression) => regex::RegexBuilder::new(expression)
            .case_insensitive(true)
            .size_limit(1 << 20)
            .build()
            .is_ok_and(|re| re.is_match(text)),
        None => text.to_lowercase().contains(&pattern.to_lowercase()),
    }
}

/// Signatures whose patterns match the text, most patterns matched first.
pub(super) fn signature_tier(
    session: &Session<'_>,
    text: &str,
    found: &mut Found<'_, '_>,
) -> Result<()> {
    let signatures = query::records(&session.conn, "kind = 'signature' ORDER BY id", &[])?;
    let mut hits: Vec<(usize, Row)> = Vec::new();
    for rec in &signatures {
        let matched: Vec<String> = rec
            .list("match")
            .into_iter()
            .filter(|p| matches(p, text))
            .collect();
        if matched.is_empty() {
            continue;
        }
        let mut row = record_row(session, rec);
        let line = crate::parse::field_line(&session.text(&rec.path).unwrap_or_default(), "match");
        for pattern in &matched {
            row.more.push(More {
                extra: Vec::new(),
                status: None,
                label: "match",
                text: format!("signature {pattern}"),
                path: Some(rec.path.clone()),
                line: Some(line),
                flags: Vec::new(),
            });
        }
        row.matched_on = Some("signature");
        hits.push((matched.len(), row));
    }
    hits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.id.cmp(&b.1.id)));
    // A matching signature is shown whatever the filter, as before.
    for (_, row) in hits {
        let id = row.id.clone();
        found.push(&id, true, Shows::Row(Box::new(row)));
    }
    Ok(())
}
