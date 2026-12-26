//! A citation as the index holds it: the columns, one row read, and the
//! name of what it points at (#1391: moved below their users).
use crate::parse::cite::tokens;
use crate::stale::Cite;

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
