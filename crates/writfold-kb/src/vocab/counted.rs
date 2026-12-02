//! Counted relations (#284): a relation file's `each_from` asks each asset
//! of its `from` kinds (a subkind counts, through `is_a`) for one, some
//! or at most one end. The ends of a subject are the distinct resolved
//! targets of its relationship records of that type; a link whose status
//! is a final state of the relation's lifecycle, or a built-in closed
//! word, is not an end. [`writfold_core::vocab::counted`] decides; this
//! finds the ends (tested IO). Judged by `kb vocab check` and `kb context`
//! (never on `find` rows) and refused at `record link` on an excess.
use super::places::{Owner, Place, end_kind, owner};
use super::places_rel::{Table, listed_end};
use super::{Decl, EachFrom, Parsed, Relation, Vocabulary};
use crate::emit::Row;
use crate::index::query::Rec;
use crate::session::Session;
use rusqlite::Connection;
use std::collections::HashMap;
use writfold_core::guard::Fact;
use writfold_core::vocab::{Ask, counted, placed};

/// Statuses no lifecycle needs to name: a link in one is over.
const CLOSED: [&str; 2] = ["closed", "retired"];

/// The record a link's `from` names when it names exactly one (an ID or
/// another name of it), for a relationship row `r`.
const RESOLVE: &str = "(SELECT min(a.record_id) FROM aliases a \
    WHERE a.alias = json_extract(r.extra, '$.from') \
    GROUP BY a.alias HAVING COUNT(DISTINCT a.record_id) = 1)";

/// One relationship record, as the index holds it.
pub struct Link {
    pub status: String,
    /// The record's file, as the index holds it.
    pub path: String,
    /// The target the index resolved the link to; `None` when it did not.
    pub to: Option<String>,
}

/// The relationship records of a KB (or of one subject), by `(from, type)`.
pub struct Ends {
    /// Every relationship file parsed.
    whole: bool,
    by: HashMap<(String, String), Vec<Link>>,
}

/// Whether any relation of the vocabulary asks for a count.
pub fn needed(v: &Vocabulary) -> bool {
    v.relations.read().any(|r| r.each_from.is_some())
}

impl Ends {
    /// The relationship records of `subject`, or of every record.
    pub fn load(conn: &Connection, subject: Option<&str>) -> Self {
        let bad = "SELECT COUNT(*) FROM files WHERE parse_status <> 'ok' \
                   AND path GLOB 'inventory/relationships/*'";
        let bad: rusqlite::Result<i64> = conn.query_row(bad, [], |r| r.get(0));
        let mut ends = Ends {
            whole: bad.is_ok_and(|n| n == 0),
            by: HashMap::new(),
        };
        // A query that failed is an index that cannot be told: not whole.
        ends.whole &= ends.read(conn, subject).is_ok();
        ends
    }

    fn read(&mut self, conn: &Connection, subject: Option<&str>) -> rusqlite::Result<()> {
        // A link's `from` may be an alternate name: it counts for the asset
        // the index resolves it to (law R), as reads do.
        let sql = format!(
            "SELECT src, ty, status, dst, path FROM (SELECT COALESCE({RESOLVE}, \
            json_extract(r.extra, '$.from')) AS src, json_extract(r.extra, '$.type') AS ty, \
            r.status AS status, r.path AS path, (SELECT dst FROM edges e WHERE e.prov_path = r.path \
            AND e.origin = 'authored' LIMIT 1) AS dst FROM records r \
            WHERE r.kind = 'relationship' AND r.path GLOB 'inventory/relationships/*') \
            WHERE ?1 IS NULL OR src = ?1"
        );
        let mut st = conn.prepare_cached(&sql)?;
        let rows = st.query_map([subject], |r| {
            let key = (r.get::<_, String>(0)?, r.get::<_, String>(1)?);
            let status: Option<String> = r.get(2)?;
            let to: Option<String> = r.get(3)?;
            Ok((key, status.unwrap_or_default(), to, r.get::<_, String>(4)?))
        })?;
        for row in rows {
            let (key, status, to, path) = row?;
            let link = Link { status, path, to };
            self.by.entry(key).or_default().push(link);
        }
        Ok(())
    }

    fn of(&self, subject: &str, ty: &str) -> &[Link] {
        let key = (subject.to_owned(), ty.to_owned());
        self.by.get(&key).map_or(&[], Vec::as_slice)
    }
}

/// The relation declaration a count is read from: the vocabulary, the
/// relation and the namespace of its file.
type Rel<'a> = (&'a Vocabulary, &'a Relation, &'a str);

/// What a relation's links do not count, and whether that could be told:
/// the final states of its lifecycle are not ends.
fn closed((v, rel, ns): Rel<'_>) -> (Vec<String>, bool) {
    let mut words: Vec<String> = CLOSED.iter().map(|w| (*w).to_owned()).collect();
    match Table::of(v, ns, rel.lifecycle.as_deref()) {
        Table::Declared(l) => words.extend(l.finals.iter().cloned()),
        Table::Unread => return (words, false),
        Table::Builtin => {}
    }
    (words, true)
}

fn ask_of(each: EachFrom) -> Ask {
    match each {
        EachFrom::One => Ask::One,
        EachFrom::Some => Ask::Some,
        EachFrom::AtMostOne => Ask::AtMostOne,
    }
}

fn phrase(each: EachFrom) -> &'static str {
    match each {
        EachFrom::One => "one",
        EachFrom::Some => "at least one",
        EachFrom::AtMostOne => "at most one",
    }
}

/// The live ends of a subject over one relation: each distinct target
/// (in the order met) with the files of the links that name it, and
/// whether they are the whole of it.
fn traced<'e>(ends: &'e Ends, rel: Rel<'_>, (id, ty): (&str, &str)) -> Traced<'e> {
    let (closed, told) = closed(rel);
    let mut whole = ends.whole && told;
    let mut seen: Vec<(String, Vec<&str>)> = Vec::new();
    for link in ends.of(id, ty) {
        if told && closed.contains(&link.status) {
            continue;
        }
        match (
            &link.to,
            seen.iter_mut().find(|(t, _)| Some(t) == link.to.as_ref()),
        ) {
            (Some(_), Some((_, paths))) => paths.push(&link.path),
            (Some(to), None) => seen.push((to.clone(), vec![&link.path])),
            (None, _) => whole = false,
        }
    }
    (seen, whole)
}

type Traced<'e> = (Vec<(String, Vec<&'e str>)>, bool);

/// The ends of a subject over one relation: the distinct targets (in the
/// order met), and whether they are the whole of it.
fn distinct(ends: &Ends, rel: Rel<'_>, key: (&str, &str)) -> (Vec<String>, bool) {
    let (seen, whole) = traced(ends, rel, key);
    (seen.into_iter().map(|(to, _)| to).collect(), whole)
}

/// The direct edges `kb export` derives (#330): the live ends of
/// `subject` (of kind `kind`) over the counted relation of `file`, as the
/// count reads them, each with the files of its links; and whether the
/// count is told (always, when the relation does not count the subject).
pub fn live<'e>(
    v: &Vocabulary,
    file: &Parsed<Relation>,
    ends: &'e Ends,
    (subject, kind): (&str, Option<&str>),
) -> Traced<'e> {
    let Ok(rel) = &file.value else {
        return (Vec::new(), false);
    };
    let here: Rel<'_> = (v, rel, &file.ns);
    let (seen, whole) = traced(ends, here, (subject, &file.qname()));
    (seen, whole || !applies(here, kind))
}

/// Whether an asset of kind `kind` is one the relation's `from` takes.
fn applies((v, rel, ns): Rel<'_>, kind: Option<&str>) -> bool {
    match (&rel.from, kind) {
        (None, _) => true,
        (Some(words), Some(k)) => listed_end(v, ns, words, k) == Fact::Met,
        (Some(_), None) => false,
    }
}

fn line_of(text: &str, at: u32) -> u32 {
    let before = text.get(..at as usize).unwrap_or("");
    u32::try_from(before.matches('\n').count() + 1).unwrap_or(u32::MAX)
}

/// The kernel's ids for distinct names: their positions.
fn interned(names: &[String]) -> Vec<usize> {
    (0..names.len()).collect()
}

/// The places a counted relation adds to an asset.
pub fn places(v: &Vocabulary, rec: &Rec, ends: &Ends) -> Vec<Place> {
    let kind = rec.field("kind");
    let per = kind.as_deref().unwrap_or("asset");
    let mut out = Vec::new();
    for file in &v.relations.files {
        let Ok(rel) = &file.value else { continue };
        let Some(each) = &rel.each_from else { continue };
        let here: Rel<'_> = (v, rel, &file.ns);
        if !applies(here, kind.as_deref()) {
            continue;
        }
        let ty = file.qname();
        let (seen, whole) = distinct(ends, here, (&rec.id, &ty));
        let fact = counted(ask_of(each.value), whole, &interned(&seen));
        let takes = format!("{ty} takes {} per {per}; {}", phrase(each.value), rec.id);
        let why = match (fact, seen.len()) {
            (Fact::Unknown, _) => format!(
                "{takes} cannot be told: a relationship file did not read or an end does not resolve"
            ),
            (_, 0) => format!("{takes} has none"),
            (_, n) => format!("{takes} has {n}: {}", seen.join(", ")),
        };
        out.push(Place {
            name: "counted",
            word: ty,
            fit: placed(Fact::Met, fact),
            why,
            at: Decl {
                path: rel.at.path.clone(),
                line: line_of(&file.text, each.span.start),
            },
        });
    }
    out
}

/// A record's row, judged with the counts: for the verbs that read one
/// record in full (`context`), never `find`.
pub fn row(session: &Session<'_>, rec: &Rec) -> Row {
    let judged = session.vocabulary().map(|v| {
        let ends =
            (rec.kind == "asset" && needed(v)).then(|| Ends::load(&session.conn, Some(&rec.id)));
        super::places::judge_with(v, &session.conn, rec, ends.as_ref())
    });
    crate::verbs::record_row_with(session, rec, judged.as_ref())
}

/// Why `record link TYPE --from F --to T` would make an excess, or `None`.
/// Only an excess is a witness: a missing end is never refused here.
pub fn refusal(
    session: &Session<'_>,
    ty: &str,
    (from, to): (&str, &str),
    status: &str,
) -> Option<String> {
    let v = session.vocabulary()?;
    let Owner::Read(hit) = owner(&v.relations, "", ty) else {
        return None;
    };
    let each = hit.each_from.as_ref()?;
    if each.value == EachFrom::Some {
        return None;
    }
    let here: Rel<'_> = (v, hit.decl, hit.ns);
    let kind = end_kind(&session.conn, from).ok();
    if !applies(here, kind.as_deref()) {
        return None;
    }
    let (closed, told) = closed(here);
    if !told || closed.iter().any(|w| w == status) {
        return None;
    }
    let ends = Ends::load(&session.conn, Some(from));
    let (mut seen, _) = distinct(&ends, here, (from, ty));
    if seen.iter().any(|e| e == to) {
        return None;
    }
    let had = seen.join(", ");
    seen.push(to.to_owned());
    if counted(ask_of(each.value), false, &interned(&seen)) != Fact::Unmet {
        return None;
    }
    let at = Decl {
        path: hit.at.path.clone(),
        line: line_of(hit.text, each.span.start),
    };
    let per = kind.as_deref().unwrap_or("asset");
    Some(format!(
        "{ty} takes {} per {per}; {from} already has {had}, so linking {to} would make {} ({})",
        phrase(each.value),
        seen.len(),
        super::admit::shown(&at)
    ))
}
