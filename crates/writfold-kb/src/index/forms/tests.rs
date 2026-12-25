//! After any change of the records' names or of a file's sections, the
//! three tables are what they would be if they were made from nothing.
use super::*;
use crate::index::derive;
use crate::index::schema::ddl;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;
type Rows = BTreeSet<(String, String, String, String)>;

/// `forms`, `heads` and `words` as the index holds them.
fn held_rows(conn: &Connection) -> TestResult<[Rows; 3]> {
    let read = |sql: &str| -> TestResult<Rows> {
        let mut statement = conn.prepare(sql)?;
        let rows = statement.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    };
    Ok([
        read("SELECT norm, CAST(rank AS TEXT), id, form FROM forms")?,
        read("SELECT norm, path, CAST(ord AS TEXT), '' FROM heads")?,
        read("SELECT word, norm, '', '' FROM words")?,
    ])
}

/// The three tables worked out from `records`, `aliases` and `sections`
/// alone.
fn wanted_rows(conn: &Connection) -> TestResult<[Rows; 3]> {
    let (mut forms, mut heads, mut words) = (Rows::new(), Rows::new(), Rows::new());
    let mut part = |normed: &str| {
        for word in tokens(normed) {
            words.insert((
                word.to_owned(),
                normed.to_owned(),
                String::new(),
                String::new(),
            ));
        }
    };
    let mut statement = conn.prepare("SELECT id, title FROM records")?;
    let records = statement.query_map([], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
    })?;
    for record in records {
        let (id, title) = record?;
        for (rank, form) in (0_u8..).zip(written(&id, title.as_deref())) {
            if let Some(form) = form {
                part(&norm(form));
                forms.insert((norm(form), rank.to_string(), id.clone(), form.to_owned()));
            }
        }
    }
    let mut statement = conn.prepare("SELECT record_id, alias FROM aliases")?;
    let aliases = statement.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get(1)?)))?;
    for alias in aliases {
        let (id, alias): (String, String) = alias?;
        part(&norm(&alias));
        forms.insert((norm(&alias), ALIAS.to_string(), id, alias));
    }
    let mut statement = conn.prepare("SELECT name, path, ord FROM sections")?;
    let sections = statement.query_map([], |r| {
        Ok((r.get::<_, String>(0)?, r.get(1)?, r.get::<_, i64>(2)?))
    })?;
    for section in sections {
        let (name, path, ord): (String, String, i64) = section?;
        part(&norm(&name));
        heads.insert((norm(&name), path, ord.to_string(), String::new()));
    }
    Ok([forms, heads, words])
}

/// The sections of `path` replaced, as a refresh of the file replaces them.
fn sections(tx: &Transaction<'_>, path: &str, names: &[&str]) -> rusqlite::Result<()> {
    heads_drop(tx, path)?;
    tx.execute("DELETE FROM sections WHERE path = ?1", [path])?;
    for (ord, name) in names.iter().enumerate() {
        tx.execute(
            "INSERT INTO sections VALUES (?1, ?2, ?3, 1, 1)",
            (path, ord, name),
        )?;
    }
    heads_put(tx, path, names.iter().copied())
}

#[test]
fn after_each_change_the_tables_are_those_made_from_nothing() -> TestResult {
    let mut conn = Connection::open_in_memory()?;
    conn.execute_batch(&ddl(false))?;
    // Each step changes what the files claim or what sections they have;
    // the keys are made again after it, as a refresh makes them.
    let steps: [&str; 9] = [
        "INSERT INTO claims(path, id, kind, line, title, extra) VALUES
           ('a.md', 'ticket:HBR-1', 'ticket', 1, 'Harbor API', '{}'),
           ('b.md', 'docs/harbor-api', 'doc', 1, NULL, '{}'),
           ('c.md', 'HBR-2', 'ticket', 1, 'Harbor API', '{}');
         INSERT INTO claim_aliases VALUES ('a.md', 'harbor', 'alias'), ('a.md', 'harbor', 'id'),
           ('c.md', 'Harbor', 'alias'), ('c.md', 'quay worker', 'alias');",
        // A title changes, and with it one form of four.
        "UPDATE claims SET title = 'Quay worker' WHERE path = 'a.md'",
        // A title goes; the same words stay as another record's alias.
        "UPDATE claims SET title = NULL WHERE path = 'a.md'",
        // An alias goes that another record has in another case.
        "DELETE FROM claim_aliases WHERE path = 'a.md'",
        // A record takes another ID.
        "UPDATE claims SET id = 'ticket:HBR-9' WHERE path = 'a.md'",
        // Two files claim one ID: the later one is a duplicate without names.
        "UPDATE claims SET id = 'HBR-2' WHERE path = 'a.md'",
        // The first claimant goes, and the other becomes the record.
        "DELETE FROM claims WHERE path = 'a.md'",
        "DELETE FROM claim_aliases WHERE path = 'c.md' AND alias = 'Harbor'",
        "DELETE FROM claims; DELETE FROM claim_aliases",
    ];
    let files: [(&str, &[&str]); 9] = [
        ("a.md", &["Summary", "Harbor API", "Summary"]),
        ("b.md", &["summary", "Open questions"]),
        ("a.md", &["Summary"]),
        ("a.md", &["Harbor  api!", "Österreich"]),
        ("b.md", &[]),
        ("c.md", &["Open Questions", "???"]),
        ("a.md", &[]),
        ("c.md", &["Open questions"]),
        ("c.md", &[]),
    ];
    let mut seen = Rows::new();
    for (step, (path, names)) in steps.iter().zip(files) {
        let tx = conn.transaction()?;
        tx.execute_batch(step)?;
        sections(&tx, path, names)?;
        derive::keys(&tx)?;
        tx.commit()?;
        let (held, wanted) = (held_rows(&conn)?, wanted_rows(&conn)?);
        assert_eq!(held, wanted, "after: {step}");
        seen.extend(held.into_iter().flatten());
    }
    // The steps did have names to store, and the last one leaves none.
    assert!(seen.len() > 40, "{}", seen.len());
    assert!(held_rows(&conn)?.iter().all(BTreeSet::is_empty));
    Ok(())
}
