//! `find`'s name tiers between `exact` and `text`, read from the names
//! the index stores in their normalized form ([`crate::index::forms`],
//! #1242), with [`writfold_core::find`]; only the question is normalized
//! here:
//!
//! - `normalized`: the query's [`norm`] (three characters or more) equals
//!   the `norm` of a record's ID, its ID after the typed prefix, its last
//!   `/` segment, its title or one of its aliases;
//! - `prefix`: the query's tokens are prefixes of one such form's tokens,
//!   in order ([`prefix_match`]), fewest unmatched tokens first. The forms
//!   compared are those with a part that the question's first part
//!   begins: no other can match;
//! - `heading`: a Markdown section's name, by `norm` or by prefix; the row
//!   is the file's record (or `doc:<path>`) and cites the section;
//! - on an empty answer, up to three [`suggestions`]: names near the
//!   query, shown as `suggested`, never as hits.
use crate::emit::{More, Row};
use crate::error::Result;
use crate::index::forms::{ALIAS, written};
use crate::index::search::{self, tolerance, trigrams};
use crate::session::Session;
use rusqlite::{Connection, OptionalExtension};
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use writfold_core::find::{norm, prefix_match, prefix_query, tokens};

/// A record's name form: (record ID, form as written, rank).
pub type Form = (String, String, u8);

/// One name hit: the node, the form as written, and where it is cited.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Named {
    pub id: String,
    pub form: String,
    pub path: Option<String>,
    pub line: Option<u32>,
}

/// A section whose name matched, before its row is asked for.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Section {
    pub id: String,
    path: String,
    ord: i64,
}

/// Every record's name forms, as written: (record ID, form, rank), for
/// the [`suggestions`] of an empty answer, which compare the names as
/// written. The rank orders a tier's hits: the whole ID, the ID after its
/// typed prefix, its last `/` segment, its title, an alias.
pub fn forms(conn: &Connection) -> Result<Vec<Form>> {
    let mut out = Vec::new();
    let mut statement = conn.prepare_cached("SELECT id, title FROM records ORDER BY id")?;
    let rows = statement.query_map([], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
    })?;
    for row in rows {
        let (id, title) = row?;
        for (rank, form) in (0u8..).zip(written(&id, title.as_deref())) {
            if let Some(form) = form {
                out.push((id.clone(), form.to_owned(), rank));
            }
        }
    }
    let mut statement =
        conn.prepare_cached("SELECT record_id, alias FROM aliases ORDER BY record_id, alias")?;
    let rows = statement.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    for row in rows {
        let (id, alias) = row?;
        out.push((id, alias, ALIAS));
    }
    Ok(out)
}

fn named(id: &str, form: &str) -> Named {
    Named {
        id: id.to_owned(),
        form: form.to_owned(),
        path: None,
        line: None,
    }
}

const STORED: &str = "SELECT id, form, rank FROM forms WHERE norm = ?1 ORDER BY rank, id, form";
const BEGINNING: &str = "SELECT norm FROM words WHERE word >= ?1 AND word < ?2";
const HEADS: &str = "SELECT path, ord FROM heads WHERE norm = ?1";
const SECTION: &str = "SELECT name, line_first FROM sections WHERE path = ?1 AND ord = ?2";
const RECORD_OF: &str = "SELECT id FROM records WHERE path = ?1 ORDER BY id LIMIT 1";

/// The stored forms of `normed`, in the order of (rank, ID, form).
fn stored(conn: &Connection, normed: &str) -> Result<Vec<Form>> {
    let mut statement = conn.prepare_cached(STORED)?;
    let rows = statement.query_map([normed], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The normalized forms, of records and of sections, that have a part
/// beginning with `first`. A part is letters and digits only, so the
/// largest code point ends the range of what `first` begins.
fn beginning(conn: &Connection, first: &str) -> Result<BTreeSet<String>> {
    let end = format!("{first}{}", char::MAX);
    let mut statement = conn.prepare_cached(BEGINNING)?;
    let rows = statement.query_map([first, end.as_str()], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Records one of whose forms normalizes to the query's form, by the
/// form's rank, then ID.
pub fn normalized(conn: &Connection, text: &str) -> Result<Vec<Named>> {
    let query = norm(text);
    if query.chars().count() < 3 {
        return Ok(Vec::new());
    }
    let hits = stored(conn, &query)?;
    let hits = hits
        .iter()
        .map(|(id, form, rank)| ((*rank, 0), named(id, form)));
    Ok(best(hits))
}

/// Records one of whose forms the query's tokens match by prefix, fewest
/// unmatched name tokens first, then by the form's rank and ID.
pub fn prefixed(conn: &Connection, text: &str) -> Result<Vec<Named>> {
    let query = norm(text);
    let words = tokens(&query);
    let Some(first) = words.first().filter(|_| prefix_query(&words)) else {
        return Ok(Vec::new());
    };
    let mut hits = Vec::new();
    for normed in beginning(conn, first)? {
        let Some(left) = prefix_match(&words, &tokens(&normed)) else {
            continue;
        };
        let left = u8::try_from(left).unwrap_or(u8::MAX);
        for (id, form, rank) in stored(conn, &normed)? {
            hits.push((id, rank, form, left));
        }
    }
    // A record's forms in the order they have always been compared in:
    // of two of its aliases that match equally well, the first is shown.
    hits.sort();
    let hits = hits
        .iter()
        .map(|(id, rank, form, left)| ((*left, *rank), named(id, form)));
    Ok(best(hits))
}

/// Each record once, at its best key, ordered by key then ID.
fn best(hits: impl Iterator<Item = ((u8, u8), Named)>) -> Vec<Named> {
    let mut kept: Vec<((u8, u8), Named)> = Vec::new();
    for (key, n) in hits {
        match kept.iter_mut().find(|(_, k)| k.id == n.id) {
            Some(slot) if key < slot.0 => *slot = (key, n),
            Some(_) => {}
            None => kept.push((key, n)),
        }
    }
    kept.sort_by(|a, b| (a.0, &a.1.id).cmp(&(b.0, &b.1.id)));
    kept.into_iter().map(|(_, n)| n).collect()
}

/// Sections whose name equals the query once normalized (first), or
/// matches it by prefix; each hit names the file's record, or `doc:<path>`.
/// A common word matches tens of thousands of sections and a `find` shows
/// few, so what a row shows of one is asked of [`heading`] for that row
/// alone (#1533).
pub fn headings(conn: &Connection, text: &str) -> Result<Vec<Section>> {
    let query = norm(text);
    if query.chars().count() < 3 {
        return Ok(Vec::new());
    }
    let words = tokens(&query);
    // (rank, path, ordinal): the query's own form first, then fewest
    // unmatched tokens, each in the order of the files and their sections.
    let mut found: BTreeSet<(usize, String, i64)> = BTreeSet::new();
    let mut of_form = |normed: &str, rank: usize| -> Result<()> {
        let mut statement = conn.prepare_cached(HEADS)?;
        let rows = statement.query_map([normed], |r| Ok((r.get(0)?, r.get(1)?)))?;
        for row in rows {
            let (path, ord) = row?;
            found.insert((rank, path, ord));
        }
        Ok(())
    };
    of_form(&query, 0)?;
    if let Some(first) = words.first().filter(|_| prefix_query(&words)) {
        for normed in beginning(conn, first)? {
            match prefix_match(&words, &tokens(&normed)) {
                Some(left) if normed != query => of_form(&normed, 1 + left)?,
                _ => {}
            }
        }
    }
    let mut record = conn.prepare_cached(RECORD_OF)?;
    let mut out: Vec<Section> = Vec::new();
    let mut ids: BTreeMap<String, String> = BTreeMap::new();
    for (_, path, ord) in found {
        let id = match ids.get(&path) {
            Some(id) => id.clone(),
            None => {
                let held: Option<String> = record.query_row([&path], |r| r.get(0)).optional()?;
                let id = held.unwrap_or_else(|| format!("doc:{path}"));
                ids.insert(path.clone(), id.clone());
                id
            }
        };
        out.push(Section { id, path, ord });
    }
    Ok(out)
}

/// The name and first line of a section [`headings`] found.
pub fn heading(conn: &Connection, section: &Section) -> Result<Named> {
    let mut statement = conn.prepare_cached(SECTION)?;
    let (form, line): (String, u32) =
        statement.query_row((&section.path, section.ord), |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(Named {
        id: section.id.clone(),
        form,
        path: Some(section.path.clone()),
        line: Some(line),
    })
}

/// Up to three nearest names for a query no tier answered: record forms
/// (`forms`, as [`forms`] read them) and section names sharing a trigram
/// with the query, ranked by edit distance to the closest form or run of
/// its words, beyond the `typo` tier's tolerance but within half the
/// query's length. Options too long or too short to be that near are not
/// compared.
pub fn suggestions(conn: &Connection, forms: &[Form], text: &str) -> Result<Vec<Named>> {
    let query = text.trim().to_lowercase();
    let length = query.chars().count();
    let grams = trigrams(&query);
    if length < 4 || grams.is_empty() {
        return Ok(Vec::new());
    }
    let allowed = tolerance(&query);
    let distance = |form: &str| {
        let lower = form.to_lowercase();
        if !grams.iter().any(|g| lower.contains(g.as_str())) {
            return None;
        }
        search::near(&query, form, length / 2)
            .map(|(d, _, _)| d)
            .filter(|d| *d > allowed)
    };
    // The section names that are near, from one reading of the table as it
    // lies: its file's record is asked for those alone, since asked for every
    // heading it was most of the time of an answer that found nothing.
    let mut sections = conn.prepare_cached("SELECT path, ord, name FROM sections")?;
    let mut rows = sections.query([])?;
    let mut headings: Vec<(String, i64, String, usize)> = Vec::new();
    while let Some(row) = rows.next()? {
        let name = row.get_ref(2)?.as_str().map_err(rusqlite::Error::from)?;
        if let Some(d) = distance(name) {
            headings.push((row.get(0)?, row.get(1)?, name.to_owned(), d));
        }
    }
    // Of two forms of a record as near, the first in the order of the files
    // and their sections is said, after the record's own.
    headings.sort_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));
    let mut record =
        conn.prepare_cached("SELECT id FROM records WHERE path = ?1 ORDER BY id LIMIT 1")?;
    let mut names: Vec<(String, String, usize)> = (forms.iter())
        .filter_map(|(id, form, _)| Some((id.clone(), form.clone(), distance(form)?)))
        .collect();
    for (path, _, name, d) in headings {
        let id: Option<String> = record.query_row([&path], |r| r.get(0)).optional()?;
        names.push((id.unwrap_or_else(|| format!("doc:{path}")), name, d));
    }
    let mut near: Vec<(usize, Named)> = Vec::new();
    for (id, form, d) in names {
        match near.iter_mut().find(|(_, n)| n.id == id) {
            Some(slot) if d < slot.0 => *slot = (d, named(&id, &form)),
            Some(_) => {}
            None => near.push((d, named(&id, &form))),
        }
    }
    near.sort_by(|a, b| (a.0, &a.1.id).cmp(&(b.0, &b.1.id)));
    Ok(near.into_iter().take(3).map(|(_, n)| n).collect())
}

/// Rows for the names nearest a phrase no tier found: status
/// `suggested`, `matched_on: "suggestion"`, flag `!suggestion`.
pub fn suggested(
    session: &Session<'_>,
    forms: &[Form],
    text: &str,
    node_row: impl Fn(&Session<'_>, &str) -> Result<Row>,
) -> Result<Vec<Row>> {
    let mut rows = Vec::new();
    for named in suggestions(&session.conn, forms, text)? {
        let mut row = node_row(session, &named.id)?;
        row.status = Some("suggested".into());
        row.matched_on = Some("suggestion");
        row.flags.push("suggestion".into());
        row.more.push(More {
            label: "match",
            text: format!("suggestion {}", named.form),
            ..More::default()
        });
        rows.push(row);
    }
    Ok(rows)
}

#[cfg(test)]
mod tests;
