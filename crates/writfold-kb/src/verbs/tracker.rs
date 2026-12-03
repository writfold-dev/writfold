//! The tracker question in rows (#31): the tracker items a record's
//! commits name (`status`, `why`), and the commits naming a tracker item
//! (`uses`). The walk and what it says are [`crate::history`]'s; these
//! are its rows, notes and trailer word. Tested, not proved.
use crate::emit::{Answer, More, Row};
use crate::error::Result;
use crate::history::{self, Found, Walked};
use crate::index::query::{self, Rec, Resolved};
use crate::session::Session;
use serde_json::json;
use std::collections::BTreeMap;
use writfold_core::guard::Fact;

/// How many commits a row shows.
const SHOWN: usize = 3;

fn short(commit: &str) -> String {
    commit.chars().take(12).collect()
}

/// The commit and key behind a line, as JSON keys.
fn keys(found: &Found) -> Vec<(&'static str, serde_json::Value)> {
    vec![
        ("commit", json!(found.commit)),
        ("trailer", json!(found.key)),
        ("reference", json!(found.reference)),
    ]
}

fn via(found: &Found) -> More {
    let (commit, key) = (short(&found.commit), &found.key);
    More {
        label: "via",
        text: format!("trailer {commit} {key}: {}", found.subject),
        extra: keys(found),
        ..More::default()
    }
}

/// The trailer word, and a note saying why when the answer is unknown.
fn told(answer: &mut Answer, walked: &Walked, what: &str) {
    answer.words.push(("tracker", walked.word().to_owned()));
    if walked.fact == Fact::Unknown {
        answer.notes.push(format!(
            "tracker: unknown: {what} over a history not read whole (law U): {}",
            walked.why.join("; ")
        ));
    }
}

/// One row for a tracker item: the record it resolves to, if one.
fn item(session: &Session<'_>, reference: &str, found: &[&Found]) -> Result<Row> {
    let mut row = Row {
        kind: "tracker",
        id: reference.to_owned(),
        text: "outside the KB".to_owned(),
        section: Some("trackers"),
        ..Row::default()
    };
    match query::resolve(&session.conn, reference)? {
        Resolved::One(rec) => {
            row.text = format!("{} {}", rec.id, rec.label());
            row.status = rec.status.clone();
            row.path = Some(rec.path.clone());
            row.line = Some(rec.line);
        }
        Resolved::Many(_) => row.flags.push("ambiguous".into()),
        Resolved::None => {}
    }
    row.more.extend(found.iter().take(SHOWN).map(|f| via(f)));
    Ok(row)
}

/// `status`: the tracker items named behind `rec`, as rows, with the word.
pub fn status(session: &Session<'_>, rec: &Rec, answer: &mut Answer) -> Result<()> {
    let walked = history::behind(session, &rec.path)?;
    let mut by_ref: BTreeMap<&str, Vec<&Found>> = BTreeMap::new();
    for found in &walked.found {
        by_ref.entry(&found.reference).or_default().push(found);
    }
    for (reference, found) in by_ref {
        answer.rows.push(item(session, reference, &found)?);
    }
    told(answer, &walked, "no tracker item was found");
    Ok(())
}

/// `why`: up to three `tracker:` lines for a decision, or one saying the
/// answer is unknown.
pub fn lines(session: &Session<'_>, rec: &Rec) -> Result<Vec<More>> {
    let walked = history::behind(session, &rec.path)?;
    if walked.fact == Fact::Unknown {
        return Ok(vec![More {
            label: "tracker",
            text: format!("unknown ({})", walked.why.join("; ")),
            flags: vec!["unknown".into()],
            ..More::default()
        }]);
    }
    let mut seen = std::collections::BTreeSet::new();
    Ok((walked.found.iter())
        .filter(|f| seen.insert(f.reference.clone()))
        .take(SHOWN)
        .map(|f| More {
            label: "tracker",
            text: format!("{} via trailer {} {}", f.reference, short(&f.commit), f.key),
            extra: keys(f),
            ..More::default()
        })
        .collect())
}

/// One row for a commit naming a tracker item, with the records at the
/// paths it touched.
fn commit_row(session: &Session<'_>, found: &Found) -> Result<Row> {
    let mut row = Row {
        kind: "commit",
        id: short(&found.commit),
        text: found.subject.clone(),
        section: Some("trailers"),
        ..Row::default()
    };
    row.more.push(More {
        label: "via",
        text: format!("trailer {}: {}", found.key, found.reference),
        extra: keys(found),
        ..More::default()
    });
    for path in &found.paths {
        let recs = query::records(&session.conn, "path = ?1 ORDER BY id", &[path])?;
        row.more.extend(recs.into_iter().map(|rec| More {
            label: "touched",
            text: format!("{} {}", rec.id, rec.label()),
            path: Some(rec.path.clone()),
            line: Some(rec.line),
            status: rec.status.clone(),
            ..More::default()
        }));
    }
    Ok(row)
}

/// `uses <reference>`: the commits naming it. `None` when `target` is not
/// a reference in the tracker vocabulary's forms.
pub fn uses(session: &Session<'_>, target: &str) -> Result<Option<Answer>> {
    let Some(reference) = history::reference(session, target) else {
        return Ok(None);
    };
    let walked = history::naming(session, &reference)?;
    let mut answer = Answer::default();
    for found in &walked.found {
        answer.rows.push(commit_row(session, found)?);
    }
    told(
        &mut answer,
        &walked,
        &format!("no commit was found naming {reference}"),
    );
    Ok(Some(answer))
}
