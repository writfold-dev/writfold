//! The TOML subset against a conforming TOML parser (#336, RFC
//! 2026-12-02-vocabulary-assurance-boundary): documents of the subset
//! read by the shipped reader (`defs::toml`, with tables) and dumped,
//! with what they mean, for `scripts/toml_subset.py`, which reads each
//! with Python's `tomllib` (TOML 1.0) and requires that every document
//! the reader accepts is TOML and means the same, and that every document
//! the reader refuses has a diagnostic. The documents: the grammar corpus
//! and the well-formedness fixtures, random documents of the page's L0
//! grammar with and without tables, and each of them cut short.
//!
//! Without `WRITFOLD_TOML_SUBSET_OUT` the test only checks that it has
//! enough of each. Tested, not proved: reading is not decision logic.
use serde_json::{Map, Value as Json, json};
use std::path::{Path, PathBuf};
use writfold_kb::defs::Sink;
use writfold_kb::defs::toml::{Dialect, Doc, Entry, Slot, Value, read_in};

#[path = "vocab_grammar/ebnf.rs"]
#[expect(
    dead_code,
    reason = "shared with vocab_grammar; this test only samples"
)]
mod ebnf;
#[path = "vocab_grammar/ebnf_parse.rs"]
mod ebnf_parse;
#[path = "vocab_grammar/ebnf_sample.rs"]
mod ebnf_sample;

use ebnf::{E, Grammar};
use ebnf_sample::Rng;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn ebnf_blocks(page: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut open: Option<String> = None;
    for line in page.lines() {
        match open.take() {
            Some(b) if line.trim_end() == "```" => out.push(b),
            Some(mut b) => {
                b.push_str(line);
                b.push('\n');
                open = Some(b);
            }
            None if line.trim_end() == "```ebnf" => open = Some(String::new()),
            None => {}
        }
    }
    out
}

fn toml_files(dir: &Path, out: &mut Vec<String>) -> TestResult {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            toml_files(&path, out)?;
        } else if path.extension().is_some_and(|e| e == "toml") {
            out.push(std::fs::read_to_string(&path)?);
        }
    }
    Ok(())
}

/// What a value means, as `tomllib` would give it.
fn meaning(v: &Value) -> Json {
    match v {
        Value::Str(t) => json!(t.text),
        Value::Int(n) => json!(n),
        Value::List(items) => Json::Array(items.iter().map(|i| json!(i.value.text)).collect()),
        Value::Ints(items) => Json::Array(items.iter().map(|i| json!(i.value)).collect()),
        Value::Bool(b) => json!(b),
    }
}

/// `entries` into `map`; with `dotted`, a key `a.b` is the key `b` of
/// table `a` (the one dotted key of the subset, `checks.<part>`, is read
/// only at the top). `None` when an entry broke.
fn put(map: &mut Map<String, Json>, entries: &[Entry], dotted: bool) -> Option<()> {
    for e in entries {
        let Slot::Value(v) = &e.value else {
            return None;
        };
        let key = &e.key.value;
        let (path, last) = match key.rsplit_once('.') {
            Some((head, last)) if dotted => (head.split('.').collect::<Vec<_>>(), last),
            _ => (Vec::new(), key.as_str()),
        };
        let mut at = &mut *map;
        for seg in path {
            let next = at.entry(seg.to_owned()).or_insert_with(|| json!({}));
            at = next.as_object_mut()?;
        }
        at.insert(last.to_owned(), meaning(&v.value));
    }
    Some(())
}

/// The document as nested tables; `None` when an entry broke.
fn document(doc: &Doc) -> Option<Json> {
    let mut top = Map::new();
    put(&mut top, &doc.entries, true)?;
    for t in &doc.tables {
        let mut at = &mut top;
        for seg in &t.path {
            let next = at.entry(seg.value.clone()).or_insert_with(|| json!({}));
            at = next.as_object_mut()?;
        }
        put(at, &t.entries, false)?;
    }
    Some(Json::Object(top))
}

/// One document as the reader reads it.
fn read(text: &str) -> Json {
    let mut sink = Sink::new("doc.toml", text);
    let doc = read_in(text, &mut sink, Dialect::Tables);
    let codes: Vec<&str> = sink
        .found
        .iter()
        .filter(|d| d.is_error())
        .map(|d| d.code)
        .collect();
    let accepted = codes.is_empty();
    let value = if accepted { document(&doc) } else { None };
    json!({"text": text, "accepted": accepted && value.is_some(), "codes": codes, "value": value})
}

fn samples(g: &Grammar, seed: u64, n: usize) -> Vec<String> {
    let mut rng = Rng(seed);
    (0..n)
        .map(|_| g.sample(&E::Ref("Doc".into()), &mut rng, 0))
        .collect()
}

fn documents() -> TestResult<Vec<String>> {
    let mut docs = Vec::new();
    toml_files(&root().join("fixtures/vocabulary-grammar"), &mut docs)?;
    toml_files(&root().join("fixtures/vocabulary-wf"), &mut docs)?;
    let page = std::fs::read_to_string(root().join("docs/writfold/vocabulary-grammar.md"))?;
    let blocks = ebnf_blocks(&page);
    let flat = Grammar::new(&blocks[..1])?;
    let tables = Grammar::new(&blocks)?;
    docs.extend(samples(&flat, 0x2545_f491_4f6c_dd1d, 600));
    docs.extend(samples(&tables, 0x9e37_79b9_7f4a_7c15, 600));
    let mut rng = Rng(0x1234_5678_9abc_def1);
    let cut: Vec<String> = docs
        .iter()
        .filter(|d| d.len() > 1)
        .map(|d| {
            let mut at = 1 + rng.below(d.len() - 1);
            while !d.is_char_boundary(at) {
                at -= 1;
            }
            d[..at].to_owned()
        })
        .collect();
    docs.extend(cut);
    Ok(docs)
}

#[test]
fn documents_of_the_subset_are_dumped_for_the_reference_parser() -> TestResult {
    let docs = documents()?;
    let read: Vec<Json> = docs.iter().map(|d| read(d)).collect();
    let accepted = read.iter().filter(|r| r["accepted"] == json!(true)).count();
    let refused = read.len() - accepted;
    assert!(accepted >= 300, "only {accepted} accepted documents");
    assert!(refused >= 300, "only {refused} refused documents");
    for r in &read {
        if r["accepted"] != json!(true) {
            let codes = r["codes"].as_array().map_or(0, Vec::len);
            assert!(codes > 0, "refused without a diagnostic: {}", r["text"]);
        }
    }
    if let Some(out) = std::env::var_os("WRITFOLD_TOML_SUBSET_OUT") {
        let lines: Vec<String> = read.iter().map(Json::to_string).collect();
        std::fs::write(out, lines.join("\n") + "\n")?;
    }
    Ok(())
}
