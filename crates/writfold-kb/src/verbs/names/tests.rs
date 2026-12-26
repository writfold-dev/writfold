//! The name tiers read from the stored forms against the name tiers as
//! they were before #1242, which compared the question with every name
//! and normalized each: the same rows, in the same order, with the same
//! form shown. The old code is kept here, as it was, for that.
use super::*;
use crate::index::schema::ddl;
use crate::index::{derive, forms as stored_forms};
use rusqlite::StatementStatus;

type TestResult<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

mod old {
    use super::super::{Form, Named, best, named};
    use rusqlite::Connection;
    use writfold_core::find::{norm, prefix_match, tokens};

    pub fn normalized(forms: &[Form], text: &str) -> Vec<Named> {
        let query = norm(text);
        if query.chars().count() < 3 {
            return Vec::new();
        }
        let hits = forms
            .iter()
            .filter(|(_, form, _)| norm(form) == query)
            .map(|(id, form, rank)| ((*rank, 0), named(id, form)));
        best(hits)
    }

    pub fn prefixed(forms: &[Form], text: &str) -> Vec<Named> {
        let query = norm(text);
        let words = tokens(&query);
        let hits = forms.iter().filter_map(|(id, form, rank)| {
            let left = prefix_match(&words, &tokens(&norm(form)))?;
            let left = u8::try_from(left).unwrap_or(u8::MAX);
            Some(((left, *rank), named(id, form)))
        });
        best(hits)
    }

    pub fn headings(conn: &Connection, text: &str) -> rusqlite::Result<Vec<Named>> {
        let query = norm(text);
        if query.chars().count() < 3 {
            return Ok(Vec::new());
        }
        let words = tokens(&query);
        let mut statement = conn.prepare_cached(
            "SELECT s.path, s.name, s.line_first, \
             (SELECT r.id FROM records r WHERE r.path = s.path ORDER BY r.id LIMIT 1) \
             FROM sections s ORDER BY s.path, s.ord",
        )?;
        let rows = statement.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, u32>(2)?,
                r.get::<_, Option<String>>(3)?,
            ))
        })?;
        let mut found: Vec<(usize, Named)> = Vec::new();
        for row in rows {
            let (path, name, line, record) = row?;
            let normed = norm(&name);
            let rank = match normed == query {
                true => 0,
                false => match prefix_match(&words, &tokens(&normed)) {
                    Some(left) => 1 + left,
                    None => continue,
                },
            };
            let id = record.unwrap_or_else(|| format!("doc:{path}"));
            found.push((
                rank,
                Named {
                    id,
                    form: name,
                    path: Some(path),
                    line: Some(line),
                },
            ));
        }
        found.sort_by(|a, b| (a.0, &a.1.path).cmp(&(b.0, &b.1.path)));
        Ok(found.into_iter().map(|(_, n)| n).collect())
    }
}

/// Numbers that are the same on every run.
struct Pick(u64);

impl Pick {
    fn below(&mut self, n: usize) -> usize {
        self.0 = (self.0)
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from((self.0 >> 33) % (n as u64)).unwrap_or(0)
    }

    fn of<'a>(&mut self, all: &[&'a str]) -> &'a str {
        all[self.below(all.len())]
    }

    /// One to four parts: mixed case, digits, letters outside ASCII, parts
    /// that begin other parts, joined by what `norm` takes for a gap or
    /// by nothing.
    fn name(&mut self) -> String {
        const PARTS: [&str; 18] = [
            "harbor",
            "Harbor",
            "HARBOR",
            "harbour",
            "api",
            "API",
            "v2",
            "V2",
            "quay",
            "worker",
            "work",
            "Österreich",
            "österreich",
            "日本",
            "日本語",
            "x1",
            "2024",
            "a",
        ];
        const GAPS: [&str; 9] = ["-", "_", " ", "/", ".", "--", " - ", "", "!"];
        let mut out = String::new();
        for at in 0..=self.below(4) {
            if at > 0 {
                out.push_str(self.of(&GAPS));
            }
            out.push_str(self.of(&PARTS));
        }
        out
    }

    /// A name, or a name cut short, or one with its parts cut short.
    fn question(&mut self) -> String {
        let name = self.name();
        match self.below(4) {
            0 => name,
            1 => name.chars().take(1 + self.below(8)).collect(),
            2 => name.to_uppercase(),
            _ => (name.split(['-', ' ', '/']))
                .map(|part| part.chars().take(2 + self.below(3)).collect::<String>())
                .collect::<Vec<_>>()
                .join(" "),
        }
    }
}

/// An index of `records` records and three sections a file, with the
/// names stored as a build stores them. One name is on several records.
fn index(seed: u64, records: usize) -> TestResult<(Connection, Pick)> {
    let mut conn = Connection::open_in_memory()?;
    conn.execute_batch(&ddl(false))?;
    let mut pick = Pick(seed);
    let tx = conn.transaction()?;
    for n in 0..records {
        let path = format!("notes/{n:04}.md");
        let kind = pick.of(&["ticket", "ev", "decision"]);
        let id = match pick.below(3) {
            0 => format!("{kind}:{}", pick.name()),
            1 => format!("{}/{}", pick.name(), pick.name()),
            _ => pick.name(),
        };
        let title = (pick.below(4) > 0).then(|| pick.name());
        tx.execute(
            "INSERT INTO claims(path, id, kind, line, title, extra) VALUES (?1, ?2, ?3, 1, ?4, '{}')",
            (&path, &id, kind, &title),
        )?;
        for source in ["alias", "id"].iter().take(pick.below(3)) {
            let alias = pick.name();
            tx.execute(
                "INSERT OR IGNORE INTO claim_aliases VALUES (?1, ?2, ?3)",
                (&path, &alias, source),
            )?;
        }
        let names: Vec<String> = (0..3).map(|_| pick.name()).collect();
        for (ord, name) in names.iter().enumerate() {
            tx.execute(
                "INSERT INTO sections VALUES (?1, ?2, ?3, ?2, ?2)",
                (&path, ord, name),
            )?;
        }
        stored_forms::heads_put(&tx, &path, names.iter().map(String::as_str))?;
    }
    derive::keys(&tx)?;
    tx.commit()?;
    Ok((conn, pick))
}

#[test]
fn the_tiers_read_from_the_stored_forms_answer_as_the_tiers_that_read_every_name() -> TestResult {
    for seed in 1..=6 {
        let (conn, mut pick) = index(seed, 150)?;
        let all = forms(&conn)?;
        let mut hits = [0_usize; 3];
        for _ in 0..400 {
            let question = pick.question();
            let was = old::normalized(&all, &question);
            assert_eq!(
                normalized(&conn, &question)?,
                was,
                "normalized {question:?}"
            );
            hits[0] += usize::from(!was.is_empty());
            let was = old::prefixed(&all, &question);
            assert_eq!(prefixed(&conn, &question)?, was, "prefix {question:?}");
            hits[1] += usize::from(!was.is_empty());
            let was = old::headings(&conn, &question)?;
            assert_eq!(asked(&conn, &question)?, was, "heading {question:?}");
            hits[2] += usize::from(!was.is_empty());
        }
        // The questions are no use if they find nothing, or everything.
        for found in hits {
            assert!((40..400).contains(&found), "seed {seed}: {hits:?}");
        }
    }
    Ok(())
}

fn rows(conn: &Connection, sql: &str) -> TestResult<BTreeSet<Vec<String>>> {
    let mut statement = conn.prepare(sql)?;
    let columns = statement.column_count();
    let rows = statement.query_map([], |r| {
        (0..columns)
            .map(|at| {
                r.get::<_, rusqlite::types::Value>(at)
                    .map(|v| format!("{v:?}"))
            })
            .collect::<rusqlite::Result<Vec<String>>>()
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

#[test]
fn the_stored_forms_are_norm_of_the_names_read_as_before() -> TestResult {
    let (conn, _) = index(7, 150)?;
    let text = |s: &str| format!("{:?}", rusqlite::types::Value::Text(s.to_owned()));
    let number = |n: i64| format!("{:?}", rusqlite::types::Value::Integer(n));
    let mut wanted = BTreeSet::new();
    let mut parts = BTreeSet::new();
    let mut part = |normed: &str| {
        for word in tokens(normed) {
            parts.insert(vec![text(word), text(normed)]);
        }
    };
    for (id, form, rank) in forms(&conn)? {
        let normed = norm(&form);
        part(&normed);
        wanted.insert(vec![
            text(&normed),
            number(rank.into()),
            text(&id),
            text(&form),
        ]);
    }
    assert!(wanted.len() > 300);
    assert_eq!(
        rows(&conn, "SELECT norm, rank, id, form FROM forms")?,
        wanted
    );
    let mut heads = BTreeSet::new();
    let mut statement = conn.prepare("SELECT name, path, ord FROM sections")?;
    let sections = statement.query_map([], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get(2)?))
    })?;
    for section in sections {
        let (name, path, ord) = section?;
        let normed = norm(&name);
        part(&normed);
        heads.insert(vec![text(&normed), text(&path), number(ord)]);
    }
    assert_eq!(rows(&conn, "SELECT norm, path, ord FROM heads")?, heads);
    assert_eq!(rows(&conn, "SELECT word, norm FROM words")?, parts);
    Ok(())
}

/// The steps SQLite took for the statements of the name tiers.
fn steps(conn: &Connection) -> TestResult<i32> {
    let mut all = 0;
    for sql in [STORED, BEGINNING, HEADS, SECTION] {
        let statement = conn.prepare_cached(sql)?;
        if statement.get_status(StatementStatus::FullscanStep) != 0 {
            return Err(format!("a whole table was read by: {sql}").into());
        }
        all += statement.get_status(StatementStatus::VmStep);
    }
    Ok(all)
}

/// Counted work: a question that few names could match reads those names,
/// however many the index holds. Twenty times the records, and the same
/// steps but for the rows found.
#[test]
fn a_question_reads_the_names_it_could_match_and_not_every_name() -> TestResult {
    let mut counted = Vec::new();
    for records in [100, 2000] {
        let (conn, _) = index(8, records)?;
        conn.execute_batch(
            "INSERT INTO forms VALUES ('zebra-crossing', 3, 'ticket:z', 'Zebra crossing');
             INSERT INTO words VALUES ('zebra', 'zebra-crossing'), ('crossing', 'zebra-crossing');",
        )?;
        let before = steps(&conn)?;
        assert_eq!(normalized(&conn, "Zebra Crossing")?.len(), 1);
        assert_eq!(prefixed(&conn, "zeb cross")?.len(), 1);
        assert!(headings(&conn, "zebra crossing")?.is_empty());
        counted.push(steps(&conn)? - before);
    }
    assert_eq!(counted[0], counted[1], "{counted:?}");
    assert!(counted[0] < 200, "{counted:?}");
    Ok(())
}

/// Every heading hit with what a row of it shows.
fn asked(conn: &Connection, text: &str) -> crate::error::Result<Vec<Named>> {
    let found = headings(conn, text)?;
    found.iter().map(|section| heading(conn, section)).collect()
}
