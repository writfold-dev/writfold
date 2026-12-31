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
use std::sync::Mutex;

const HEX_PAIR: [&str; 256] = [
    "00", "01", "02", "03", "04", "05", "06", "07", "08", "09", "0a", "0b", "0c", "0d", "0e", "0f",
    "10", "11", "12", "13", "14", "15", "16", "17", "18", "19", "1a", "1b", "1c", "1d", "1e", "1f",
    "20", "21", "22", "23", "24", "25", "26", "27", "28", "29", "2a", "2b", "2c", "2d", "2e", "2f",
    "30", "31", "32", "33", "34", "35", "36", "37", "38", "39", "3a", "3b", "3c", "3d", "3e", "3f",
    "40", "41", "42", "43", "44", "45", "46", "47", "48", "49", "4a", "4b", "4c", "4d", "4e", "4f",
    "50", "51", "52", "53", "54", "55", "56", "57", "58", "59", "5a", "5b", "5c", "5d", "5e", "5f",
    "60", "61", "62", "63", "64", "65", "66", "67", "68", "69", "6a", "6b", "6c", "6d", "6e", "6f",
    "70", "71", "72", "73", "74", "75", "76", "77", "78", "79", "7a", "7b", "7c", "7d", "7e", "7f",
    "80", "81", "82", "83", "84", "85", "86", "87", "88", "89", "8a", "8b", "8c", "8d", "8e", "8f",
    "90", "91", "92", "93", "94", "95", "96", "97", "98", "99", "9a", "9b", "9c", "9d", "9e", "9f",
    "a0", "a1", "a2", "a3", "a4", "a5", "a6", "a7", "a8", "a9", "aa", "ab", "ac", "ad", "ae", "af",
    "b0", "b1", "b2", "b3", "b4", "b5", "b6", "b7", "b8", "b9", "ba", "bb", "bc", "bd", "be", "bf",
    "c0", "c1", "c2", "c3", "c4", "c5", "c6", "c7", "c8", "c9", "ca", "cb", "cc", "cd", "ce", "cf",
    "d0", "d1", "d2", "d3", "d4", "d5", "d6", "d7", "d8", "d9", "da", "db", "dc", "dd", "de", "df",
    "e0", "e1", "e2", "e3", "e4", "e5", "e6", "e7", "e8", "e9", "ea", "eb", "ec", "ed", "ee", "ef",
    "f0", "f1", "f2", "f3", "f4", "f5", "f6", "f7", "f8", "f9", "fa", "fb", "fc", "fd", "fe", "ff",
];

const HEX_PAIR_SP: [&str; 256] = [
    "00 ", "01 ", "02 ", "03 ", "04 ", "05 ", "06 ", "07 ", "08 ", "09 ", "0a ", "0b ", "0c ",
    "0d ", "0e ", "0f ", "10 ", "11 ", "12 ", "13 ", "14 ", "15 ", "16 ", "17 ", "18 ", "19 ",
    "1a ", "1b ", "1c ", "1d ", "1e ", "1f ", "20 ", "21 ", "22 ", "23 ", "24 ", "25 ", "26 ",
    "27 ", "28 ", "29 ", "2a ", "2b ", "2c ", "2d ", "2e ", "2f ", "30 ", "31 ", "32 ", "33 ",
    "34 ", "35 ", "36 ", "37 ", "38 ", "39 ", "3a ", "3b ", "3c ", "3d ", "3e ", "3f ", "40 ",
    "41 ", "42 ", "43 ", "44 ", "45 ", "46 ", "47 ", "48 ", "49 ", "4a ", "4b ", "4c ", "4d ",
    "4e ", "4f ", "50 ", "51 ", "52 ", "53 ", "54 ", "55 ", "56 ", "57 ", "58 ", "59 ", "5a ",
    "5b ", "5c ", "5d ", "5e ", "5f ", "60 ", "61 ", "62 ", "63 ", "64 ", "65 ", "66 ", "67 ",
    "68 ", "69 ", "6a ", "6b ", "6c ", "6d ", "6e ", "6f ", "70 ", "71 ", "72 ", "73 ", "74 ",
    "75 ", "76 ", "77 ", "78 ", "79 ", "7a ", "7b ", "7c ", "7d ", "7e ", "7f ", "80 ", "81 ",
    "82 ", "83 ", "84 ", "85 ", "86 ", "87 ", "88 ", "89 ", "8a ", "8b ", "8c ", "8d ", "8e ",
    "8f ", "90 ", "91 ", "92 ", "93 ", "94 ", "95 ", "96 ", "97 ", "98 ", "99 ", "9a ", "9b ",
    "9c ", "9d ", "9e ", "9f ", "a0 ", "a1 ", "a2 ", "a3 ", "a4 ", "a5 ", "a6 ", "a7 ", "a8 ",
    "a9 ", "aa ", "ab ", "ac ", "ad ", "ae ", "af ", "b0 ", "b1 ", "b2 ", "b3 ", "b4 ", "b5 ",
    "b6 ", "b7 ", "b8 ", "b9 ", "ba ", "bb ", "bc ", "bd ", "be ", "bf ", "c0 ", "c1 ", "c2 ",
    "c3 ", "c4 ", "c5 ", "c6 ", "c7 ", "c8 ", "c9 ", "ca ", "cb ", "cc ", "cd ", "ce ", "cf ",
    "d0 ", "d1 ", "d2 ", "d3 ", "d4 ", "d5 ", "d6 ", "d7 ", "d8 ", "d9 ", "da ", "db ", "dc ",
    "dd ", "de ", "df ", "e0 ", "e1 ", "e2 ", "e3 ", "e4 ", "e5 ", "e6 ", "e7 ", "e8 ", "e9 ",
    "ea ", "eb ", "ec ", "ed ", "ee ", "ef ", "f0 ", "f1 ", "f2 ", "f3 ", "f4 ", "f5 ", "f6 ",
    "f7 ", "f8 ", "f9 ", "fa ", "fb ", "fc ", "fd ", "fe ", "ff ",
];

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

    fn collect(&mut self, fields: &[&str]) {
        self.found.clear();
        let Self { bits, found } = self;
        for field in fields {
            let bytes = field.as_bytes();
            if bytes.len() < 3 {
                continue;
            }
            let mut key = (u32::from(bytes[0].to_ascii_lowercase()) << 8)
                | u32::from(bytes[1].to_ascii_lowercase());
            for &byte in &bytes[2..] {
                key = ((key << 8) | u32::from(byte.to_ascii_lowercase())) & 0x00FF_FFFF;
                let word = (key >> 6) as usize;
                let mask = 1_u64 << (key & 63);
                if let Some(slot) = bits.get_mut(word)
                    && *slot & mask == 0
                {
                    *slot |= mask;
                    found.push(key);
                }
            }
        }
        for &key in found.iter() {
            if let Some(slot) = bits.get_mut((key >> 6) as usize) {
                *slot = 0;
            }
        }
    }
}

fn format_hex_words_into(keys: &[u32], out: &mut String) {
    out.clear();
    out.reserve(keys.len().saturating_mul(7));
    for &key in keys {
        out.push_str(HEX_PAIR[((key >> 16) & 0xFF) as usize]);
        out.push_str(HEX_PAIR[((key >> 8) & 0xFF) as usize]);
        out.push_str(HEX_PAIR_SP[(key & 0xFF) as usize]);
    }
}

fn with_seen<T>(f: impl FnOnce(&mut Seen) -> T) -> T {
    let mut seen = SPARE
        .lock()
        .ok()
        .and_then(|mut spare| spare.take())
        .unwrap_or_else(Seen::new);
    let out = f(&mut seen);
    if let Ok(mut spare) = SPARE.lock() {
        *spare = Some(seen);
    }
    out
}

/// Write the words given to `tri` for one file into a reusable buffer `out`
/// (#945), avoiding per-file allocation and UTF-8 re-validation.
pub fn words_into(fields: &[&str], out: &mut String) {
    with_seen(|seen| {
        seen.collect(fields);
        format_hex_words_into(&seen.found, out);
    });
}

/// The words given to `tri` for one file, and given again to remove it: a
/// change to what this returns is a change of the format ([`super::schema::SCHEMA`]).
pub fn words(fields: &[&str]) -> String {
    let mut out = String::new();
    words_into(fields, &mut out);
    out
}

/// The `MATCH` expression for the files that hold every trigram of `text`,
/// or `None` for a text of fewer than three bytes.
pub fn expression(text: &str) -> Option<String> {
    let mut keys = with_seen(|seen| {
        seen.collect(&[text]);
        seen.found.clone()
    });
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
        assert_eq!(crate::index::schema::SCHEMA, "12");
    }

    /// Fields are not joined: no trigram spans two of them.
    #[test]
    fn no_trigram_spans_two_fields() {
        assert_eq!(words(&["ab", "cd"]), "");
        assert_eq!(words(&["abc", "abc", "ABC"]), "616263 ");
    }
}
