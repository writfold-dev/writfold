//! The substring tier against a plain search of every file (#1235).
use super::super::{Hit, holds, substring};
use crate::index::build::Text;
use crate::index::busy::unusable;
use crate::index::schema::ddl;
use rusqlite::Connection;
use rusqlite::limits::Limit;
use std::collections::BTreeSet;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// ID, path, title, body.
type File = (String, String, Option<String>, String);

/// What the tier must answer, from the files alone: every file tested with
/// `holds` on its ID, then on its title, then on its body, each tier by ID
/// and path.
fn plain(files: &[File], text: &str, limit: usize) -> Vec<Hit> {
    if text.chars().count() < 3 {
        return Vec::new();
    }
    let mut ordered: Vec<&File> = files.iter().collect();
    ordered.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
    let mut found = Vec::new();
    let mut seen = BTreeSet::new();
    for tier in 0..3 {
        for (id, path, title, body) in &ordered {
            let held = match tier {
                0 => holds(id, text),
                1 => title.as_deref().is_some_and(|t| holds(t, text)),
                _ => holds(body, text),
            };
            if held && found.len() < limit && seen.insert(path) {
                found.push(Hit {
                    id: id.clone(),
                    title: title.clone(),
                    path: path.clone(),
                });
            }
        }
    }
    found
}

fn index(files: &[File]) -> Result<Connection, Box<dyn std::error::Error>> {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch(&ddl(true))?;
    for (id, path, title, body) in files {
        Text {
            id,
            path,
            title: title.as_deref(),
            summary: None,
            body,
        }
        .insert(&conn, true)?;
    }
    Ok(conn)
}

fn entry(id: &str, path: &str, title: Option<&str>, body: &str) -> File {
    (id.into(), path.into(), title.map(Into::into), body.into())
}

fn files() -> Vec<File> {
    let mut files = Vec::new();
    for n in (0..60_usize).rev() {
        let title = (n % 7 != 0).then(|| format!("Ledger note {}", n % 3));
        let body = format!("{}flush the harbor {n}\n", "filler\n".repeat(n % 4));
        let (id, path) = (format!("SYN-{n}"), format!("notes/{n:02}.md"));
        files.push((id, path, title, body));
    }
    for (id, path, title, body) in [
        ("twice", "twice/b.md", "Harbor", "one quartz\n"),
        ("twice", "twice/a.md", "Harbor", "one quartz\n"),
        (
            "doc:a_b.md",
            "a_b.md",
            "100% done",
            "C:\\tmp\\x and a_b or axb, 100 done\n",
        ),
        (
            "doc:q.md",
            "q.md",
            "He said \"quartz\"",
            "say \"when\" to the café and the CAFÉ\n",
        ),
        (
            "doc:u.md",
            "u.md",
            "Ünicode ÉTÉ",
            "straße, STRASSE, Ωmega ωmega; syn-5 flush\n",
        ),
        (
            "doc:nul.md",
            "nul.md",
            "Plain",
            "before\0zebra crossing, before the harbor\n",
        ),
        // A field of exactly three bytes, and one text in two fields.
        ("qjx", "three.md", "é1", "vkw"),
        ("wombat", "both.md", "Wombat", "a wombat\n"),
    ] {
        files.push(entry(id, path, Some(title), body));
    }
    files
}

/// The tier and the plain search answer alike; returns the number of rows.
fn alike(
    conn: &Connection,
    files: &[File],
    text: &str,
    limit: usize,
) -> Result<usize, Box<dyn std::error::Error>> {
    let got = substring(conn, text, limit)?;
    assert_eq!(got, plain(files, text, limit), "{text:?} {limit}");
    Ok(got.len())
}

/// Every seventh part of `text` from one character boundary to another, as
/// it is and in both ASCII cases.
fn parts(text: &str) -> Vec<String> {
    let at: Vec<usize> = (text.char_indices().map(|(i, _)| i))
        .chain([text.len()])
        .collect();
    let all = (at.iter().enumerate())
        .flat_map(|(n, &from)| at.iter().skip(n + 1).map(move |&to| (from, to)));
    all.filter_map(|(from, to)| text.get(from..to))
        .flat_map(|p| [p.to_owned(), p.to_ascii_uppercase(), p.to_ascii_lowercase()])
        .collect()
}

#[test]
fn the_tier_answers_as_a_plain_search_of_every_file() -> TestResult {
    let files = files();
    let conn = index(&files)?;
    let long = "flush the harbor ".repeat(200);
    let texts = [
        "SYN-5",
        "syn-5",
        "Ledger",
        "LEDGER NOTE 1",
        "harbor",
        "flush the",
        "quartz",
        "twice",
        "nowhere",
        "100%",
        "0% d",
        "a_b",
        "A_B",
        "C:\\tmp",
        "p\\x",
        "\"quartz\"",
        "say \"when",
        "\"\"\"",
        "café",
        "CAFÉ",
        "Café",
        "été",
        "ÉTÉ",
        "straße",
        "STRASSE",
        "ωmega",
        "Ωme",
        "zebra",
        "before",
        "a*b",
        "a AND b",
        "NEAR(",
        "%",
        "_%_",
        "qjx",
        "é1",
        "vkw",
        "wombat",
        "harbor 1\n",
        "\nflush",
        &long,
    ];
    let mut rows = 0;
    for text in texts {
        for limit in [0, 1, 3, 50, 100] {
            rows += alike(&conn, &files, text, limit)?;
            assert!(conn.is_autocommit());
        }
    }
    assert!(rows > 500, "{rows}");
    let twice: Vec<String> = (substring(&conn, "twice", 2)?.into_iter())
        .map(|hit| hit.path)
        .collect();
    assert_eq!(twice, ["twice/a.md", "twice/b.md"]);
    let tx = conn.unchecked_transaction()?;
    substring(&tx, "harbor", 3)?;
    assert!(!conn.is_autocommit());
    Ok(())
}

/// Fewer than three characters get nothing, however many bytes.
#[test]
fn a_text_of_two_characters_gets_no_rows() -> TestResult {
    let files = vec![entry("abc", "a.md", Some("日本"), "é 日本 ab")];
    let conn = index(&files)?;
    for text in ["", "a", "é", "ab", "日本", "é "] {
        assert!(substring(&conn, text, 5)?.is_empty(), "{text:?}");
    }
    assert_eq!(substring(&conn, "abc", 5)?.len(), 1);
    assert_eq!(substring(&conn, "é 日", 5)?.len(), 1);
    Ok(())
}

/// Generated KBs of a small alphabet, so that trigrams are shared and the
/// index names files that do not hold the text.
#[test]
fn the_tier_answers_alike_on_generated_files() -> TestResult {
    let alphabet: Vec<char> = "abAB é日\n_%".chars().collect();
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut text = |length: usize| -> String {
        (0..length)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                let at = usize::try_from(state % 997).unwrap_or(0) % alphabet.len();
                alphabet.get(at).copied().unwrap_or('a')
            })
            .collect()
    };
    let mut rows = 0;
    for kb in 0..8 {
        let files: Vec<File> = (0..40)
            .map(|n| {
                let id = format!("{}{}", text(3), n % 30);
                (id, format!("{n}.md"), Some(text(5)), text(10 + n * 3))
            })
            .collect();
        let conn = index(&files)?;
        for asked in 0..120 {
            // A part of a file's body, or a text that may be in none.
            let body = files.get(asked % 40).map_or("", |f| f.3.as_str());
            let part: String = body.chars().skip(asked % 7).take(3 + asked % 5).collect();
            let query = if asked % 3 == 0 {
                text(3 + (asked + kb) % 4)
            } else {
                part
            };
            rows += alike(&conn, &files, &query, 1 + asked % 20)?;
        }
    }
    assert!(rows > 1000, "{rows}");
    Ok(())
}

/// The work, counted. Every stored body here is longer than the connection
/// allows a value, so loading one is an error: a miss loads no stored row,
/// and hits of the ID or title that fill the rows load no body.
#[test]
fn a_body_is_read_only_by_the_body_tier() -> TestResult {
    let long = format!("harbor {}", "filler ".repeat(3000));
    let files: Vec<File> = (0..50)
        .map(|n| {
            entry(
                &format!("SYN-{n}"),
                &format!("{n}.md"),
                Some("Ledger_note"),
                &long,
            )
        })
        .collect();
    let conn = index(&files)?;
    conn.set_limit(Limit::SQLITE_LIMIT_LENGTH, 8000)?;
    for text in ["qqq", "a_b", "100%"] {
        assert!(substring(&conn, text, 3)?.is_empty());
    }
    assert_eq!(substring(&conn, "SYN-", 3)?.len(), 3);
    assert_eq!(substring(&conn, "ledger_", 3)?.len(), 3);
    assert!(substring(&conn, "harbor", 3).is_err());
    assert!(conn.is_autocommit());
    // A miss reads no stored row at all: with none left it still answers.
    conn.execute_batch("DELETE FROM names; DELETE FROM fts_content")?;
    assert!(substring(&conn, "qqq", 3)?.is_empty());
    Ok(())
}

#[test]
fn a_matched_row_that_is_not_stored_is_damage() -> TestResult {
    let conn = index(&files())?;
    conn.execute_batch("DELETE FROM names")?;
    let error = substring(&conn, "harbor", 3).err().ok_or("answered")?;
    let crate::error::KbError::Sqlite(error) = error else {
        return Err(format!("{error:?}").into());
    };
    assert!(unusable(&error), "{error}");
    Ok(())
}

/// Text of characters a fold might change or drop: Arabic with and
/// without vowel marks, combining accents beside their composed forms,
/// joiners, variation selectors and other marks of no width, dotted and
/// dotless I, Japanese, emoji with modifiers, and code points SQLite's
/// UTF-8 reader replaces.
const HARD: [&str; 8] = [
    "مُحَمَّدٌ كَتَبَ الدَّرْسَ محمد كتب الدرس ـــ",
    "cafe\u{301} café A\u{30A}ngstro\u{308}m Ångström e\u{300}\u{301}\u{302}x",
    "क\u{94d}\u{200d}ष a\u{200d}b\u{200c}c so\u{ad}ft \u{200f}\u{feff}mark x\u{fe0f}y",
    "İstanbul ISTANBUL ıspanak i\u{307}z KELVIN \u{212a} ſtraße ẞ",
    "東京都の天気は晴れです。ｶﾞｷﾞ がぎ か\u{3099} ＡＢＣａｂｃ",
    "ok 👍🏽 family 👨\u{200d}👩\u{200d}👧 flag 🇪🇬 1\u{fe0f}\u{20e3} 𝔘𝔫𝔦 𐐀𐐨",
    "Σίσυφος ΣΊΣΥΦΟΣ ǅ ǈ Ⅻ ⓐⒶ Ꭰꭰ",
    "a\u{fffe}b\u{ffff}c\u{fffd}d \u{e000}\u{10fffd} \u{1}\u{7f}\t \"q\" 'r' (s*) ^t:u+v-",
];

/// Every part of every hard text, from one character boundary to another, in
/// both ASCII cases, finds what a plain search of every file finds: a
/// missed file would fail here.
#[test]
fn every_part_of_hard_text_is_found_as_a_plain_search_finds_it() -> TestResult {
    let files: Vec<File> = (HARD.iter().enumerate())
        .map(|(n, body)| entry(&format!("f{n}"), &format!("{n}.md"), None, body))
        .collect();
    let conn = index(&files)?;
    let mut asked = 0;
    for text in HARD {
        for query in parts(text) {
            alike(&conn, &files, &query, HARD.len())?;
            asked += 1;
        }
    }
    assert!(asked > 10_000, "{asked}");
    Ok(())
}

/// A long text is one question of thousands of terms joined by `AND`.
#[test]
fn a_text_of_thousands_of_trigrams_is_one_question() -> TestResult {
    let long: String = (0..800).map(|n| format!("{n:05}")).collect();
    let files = vec![entry("long", "long.md", None, &long)];
    let conn = index(&files)?;
    assert_eq!(alike(&conn, &files, &long, 3)?, 1);
    assert_eq!(alike(&conn, &files, &format!("{long}x"), 3)?, 0);
    Ok(())
}
