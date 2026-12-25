//! The trigrams of a file, computed here and given to FTS5 once each (#1235).
//!
//! `tri` records only that a trigram is in a file (`detail = none`), so
//! giving FTS5 the whole text made it look every token up to learn, mostly,
//! that it had it already; its in-memory hash spreads three-byte keys badly,
//! which made each look-up long. Here a trigram is three bytes of the UTF-8
//! text with ASCII letters in lower case, and a file's different trigrams
//! are written once each as words of six hex digits.
//!
//! What `find` needs of them: a text that is in a file in the sense of
//! [`super::search::contains`] (ASCII case folded, other bytes as they are)
//! has every one of its trigrams among the file's. Containment of strings
//! is containment of their bytes, and both sides are folded alike, so this
//! holds for any text, in any script.
use std::fmt::Write as _;
use std::sync::Mutex;

/// One bit for each of the 2^24 trigrams, and the ones set, so that only
/// those are cleared for the next file.
struct Seen {
    bits: Vec<u64>,
    found: Vec<u32>,
}

/// The set of the last call, kept for the next one. A caller that finds
/// none, or another thread holding it, makes its own.
static SPARE: Mutex<Option<Seen>> = Mutex::new(None);

impl Seen {
    fn new() -> Self {
        Self {
            bits: vec![0; 1 << 18],
            found: Vec::new(),
        }
    }
}

/// The different trigrams of `fields`, each field by itself, in the order
/// they first occur.
fn distinct(fields: &[&str]) -> Vec<u32> {
    let spare = SPARE.lock().ok().and_then(|mut spare| spare.take());
    let mut seen = spare.unwrap_or_else(Seen::new);
    let Seen { bits, found } = &mut seen;
    for field in fields {
        let mut key = 0_u32;
        for (at, byte) in field.bytes().enumerate() {
            key = ((key << 8) | u32::from(byte.to_ascii_lowercase())) & 0x00FF_FFFF;
            if at < 2 {
                continue;
            }
            let (word, bit) = (usize::try_from(key >> 6).unwrap_or(0), key & 63);
            if let Some(slot) = bits.get_mut(word)
                && *slot & (1 << bit) == 0
            {
                *slot |= 1 << bit;
                found.push(key);
            }
        }
    }
    for key in found.iter() {
        if let Some(slot) = bits.get_mut(usize::try_from(key >> 6).unwrap_or(0)) {
            *slot = 0;
        }
    }
    let keys = std::mem::take(found);
    if let Ok(mut spare) = SPARE.lock() {
        *spare = Some(seen);
    }
    keys
}

/// The words given to `tri` for one file, and given again to remove it: a
/// change to what this returns is a change of the format ([`super::schema::SCHEMA`]).
pub fn words(fields: &[&str]) -> String {
    let keys = distinct(fields);
    let mut out = String::with_capacity(keys.len().saturating_mul(7));
    for key in keys {
        // Writing to a String cannot fail.
        if write!(out, "{key:06x} ").is_err() {
            break;
        }
    }
    out
}

/// The `MATCH` expression for the files that hold every trigram of `text`,
/// or `None` for a text of fewer than three bytes.
pub fn expression(text: &str) -> Option<String> {
    let mut keys = distinct(&[text]);
    keys.sort_unstable();
    let terms: Vec<String> = keys.iter().map(|key| format!("\"{key:06x}\"")).collect();
    (!terms.is_empty()).then(|| terms.join(" AND "))
}

#[cfg(test)]
mod tests {
    use super::{expression, words};
    use crate::index::search::contains;

    /// Every text contained in a file has all of its trigrams among the
    /// file's: over hard Unicode, both cases, and every cut of the file.
    #[test]
    fn a_contained_text_has_its_trigrams_in_the_file() {
        let files = [
            "Asset-017 consumes ASSET-107; see İstanbul, STRASSE and straße.",
            "日本語のテキスト、全角ＡＢＣ and a\u{0301}ccents; 100% _under_ \\slash \"quote\"",
            "\u{1F600}\u{1F601} emoji, tab\there, nul-free, ǅ ǆ Ǆ, ΣΑΣ σας",
        ];
        for file in files {
            let given = words(&[file]);
            let have: std::collections::BTreeSet<&str> = given.split(' ').collect();
            let chars: Vec<(usize, char)> = file.char_indices().collect();
            for (i, (from, _)) in chars.iter().enumerate() {
                for (to, c) in chars.iter().skip(i) {
                    let part = file.get(*from..to + c.len_utf8()).unwrap_or_default();
                    for text in [
                        part.to_owned(),
                        part.to_ascii_uppercase(),
                        part.to_ascii_lowercase(),
                    ] {
                        assert!(contains(file, &text));
                        let Some(asked) = expression(&text) else {
                            assert!(text.len() < 3);
                            continue;
                        };
                        for term in asked.split(" AND ") {
                            assert!(have.contains(term.trim_matches('"')), "{text:?} {term}");
                        }
                    }
                }
            }
        }
    }

    /// For ASCII text the trigrams are FTS5's own: the terms its trigram
    /// tokenizer (`case_sensitive 0`) indexes for the same text, over
    /// generated text with every printable character and both cases.
    #[test]
    fn ascii_trigrams_are_those_of_the_fts5_tokenizer() -> Result<(), Box<dyn std::error::Error>> {
        let conn = rusqlite::Connection::open_in_memory()?;
        conn.execute_batch(
            "CREATE VIRTUAL TABLE t USING fts5(x, tokenize = 'trigram case_sensitive 0', detail = none);
             CREATE VIRTUAL TABLE v USING fts5vocab(t, 'row');",
        )?;
        let mut state = 0x2545_F491_4F6C_DD1D_u64;
        for length in [0_usize, 1, 2, 3, 4, 17, 400, 5000] {
            let text: String = (0..length)
                .map(|_| {
                    state ^= state << 13;
                    state ^= state >> 7;
                    state ^= state << 17;
                    // Printable ASCII, the newline and the tab.
                    match u8::try_from(state % 97).unwrap_or(0) {
                        95 => '\n',
                        96 => '\t',
                        n => char::from(32 + n),
                    }
                })
                .collect();
            conn.execute("DELETE FROM t", [])?;
            conn.execute("INSERT INTO t(x) VALUES (?1)", [&text])?;
            let theirs: std::collections::BTreeSet<String> = conn
                .prepare("SELECT term FROM v")?
                .query_map([], |r| r.get::<_, String>(0))?
                .collect::<rusqlite::Result<_>>()?;
            let ours: std::collections::BTreeSet<String> = words(&[&text])
                .split_whitespace()
                .map(|word| {
                    let bytes: Vec<u8> = (0..3)
                        .filter_map(|i| word.get(i * 2..i * 2 + 2))
                        .filter_map(|pair| u8::from_str_radix(pair, 16).ok())
                        .collect();
                    String::from_utf8_lossy(&bytes).into_owned()
                })
                .collect();
            assert_eq!(ours, theirs, "length {length}");
        }
        Ok(())
    }

    /// `contains` and `words` fold alike: two characters of one or two
    /// bytes are the same to the one exactly when they are to the other.
    #[test]
    fn contains_and_the_trigrams_fold_alike() {
        let texts: Vec<String> = ('\0'..='\u{ff}').map(|c| format!("xx{c}")).collect();
        let grams: Vec<String> = texts.iter().map(|t| words(&[t])).collect();
        for (a, ga) in texts.iter().zip(&grams) {
            for (b, gb) in texts.iter().zip(&grams) {
                assert_eq!(contains(a, b), ga == gb, "{a:?} {b:?}");
            }
        }
    }

    /// The words are part of the format: a row is removed by giving them
    /// again. A change here needs a new `SCHEMA`.
    #[test]
    fn the_words_of_a_fixed_text_are_these() {
        assert_eq!(
            words(&["AbC-1", "é日", "abc\n"]),
            "616263 62632d 632d31 c3a9e6 a9e697 e697a5 62630a "
        );
        assert_eq!(crate::index::schema::SCHEMA, "10");
    }

    /// Fields are not joined: no trigram spans two of them.
    #[test]
    fn no_trigram_spans_two_fields() {
        assert_eq!(words(&["ab", "cd"]), "");
        assert_eq!(words(&["abc", "abc", "ABC"]), "616263 ");
    }
}
