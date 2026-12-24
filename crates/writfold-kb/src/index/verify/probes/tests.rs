use super::{run, texts};
use crate::index::build::Text;
use crate::index::grams;
use crate::index::schema::ddl;
use rusqlite::Connection;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Files whose bodies end, each in its own way, in a part found nowhere
/// else in them.
fn index() -> Result<Connection, Box<dyn std::error::Error>> {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch(&ddl(true))?;
    for n in 0..6 {
        let body =
            format!("Harbor ledger {n}: Ünïcode éàü, 東京都の天気, 👍🏽👨👩 and\nq{n}zx{n}wv{n}kj");
        Text {
            id: &format!("SYN-{n}"),
            title: Some("A title"),
            summary: None,
            body: &body,
            path: &format!("{n}.md"),
        }
        .insert(&conn, true)?;
    }
    Ok(conn)
}

/// Replace the trigrams of the file at `path` with those of `fields`.
fn replace(conn: &Connection, path: &str, fields: &[&str]) -> TestResult {
    let row: i64 = conn.query_row("SELECT row FROM names WHERE path = ?1", [path], |r| {
        r.get(0)
    })?;
    let (id, title, body): (String, String, String) = conn.query_row(
        "SELECT n.id, n.title, f.c3 FROM names n JOIN fts_content f ON f.id = n.row WHERE n.row = ?1",
        [row],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    conn.execute(
        "INSERT INTO tri(tri, rowid, grams) VALUES ('delete', ?1, ?2)",
        (row, grams::words(&[&id, &title, &body])),
    )?;
    conn.execute(
        "INSERT INTO tri(rowid, grams) VALUES (?1, ?2)",
        (row, grams::words(fields)),
    )?;
    Ok(())
}

#[test]
fn a_sound_index_answers_every_probe() -> TestResult {
    let conn = index()?;
    let found = run(&conn)?;
    assert_eq!(found.difference, None);
    assert!(found.asked >= 12, "{}", found.asked);
    let asked = texts(&conn)?;
    assert_eq!(asked, texts(&conn)?, "a run repeats");
    for width in [2, 3, 4] {
        let all = |t: &String| t.chars().all(|c| c.len_utf8() == width);
        assert!(asked.iter().any(all), "{width} {asked:?}");
    }
    assert!(
        asked.iter().any(|t| t.chars().nth(1) == Some('\n')),
        "{asked:?}"
    );
    assert!(asked.iter().all(|t| (3..=12).contains(&t.chars().count())));
    Ok(())
}

#[test]
fn a_file_without_its_trigrams_is_found() -> TestResult {
    for n in 0..6 {
        let conn = index()?;
        replace(&conn, &format!("{n}.md"), &[])?;
        let found = run(&conn)?.difference.ok_or("nothing found")?;
        assert!(found.ends_with(&format!(" in {n}.md")), "{found}");
    }
    Ok(())
}

/// A `grams` that drops the last trigram of each field, as an index built
/// with one holds it: the same as the field without its last character,
/// where that character is one byte and its trigram is nowhere else.
#[test]
fn a_grams_that_drops_the_last_trigram_is_found() -> TestResult {
    let conn = index()?;
    let files: Vec<(String, String, String, String)> = conn
        .prepare(
            "SELECT n.path, n.id, n.title, f.c3 FROM names n JOIN fts_content f ON f.id = n.row",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let cut = |text: &str| {
        let mut text = text.to_owned();
        text.pop();
        text
    };
    for (path, id, title, body) in files {
        replace(&conn, &path, &[&cut(&id), &cut(&title), &cut(&body)])?;
    }
    let found = run(&conn)?.difference.ok_or("nothing found")?;
    assert!(found.contains(" in "), "{found}");
    Ok(())
}

#[test]
fn an_index_of_no_files_has_nothing_to_ask() -> TestResult {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch(&ddl(true))?;
    let found = run(&conn)?;
    assert_eq!((found.asked, found.difference), (0, None));
    Ok(())
}
