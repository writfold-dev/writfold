//! `docs/writfold/vocabulary-grammar.md` is held to the readers (#303).
//! The page's `ebnf` blocks are read into a small recogniser (test only,
//! `vocab_grammar/ebnf.rs`) and compared with `decl::kind`,
//! `decl::relation` and `decl_life::lifecycle`:
//!
//! - a golden corpus, `fixtures/vocabulary-grammar/{accept,reject}/`: the
//!   grammar accepts a file exactly when the reader reports no `syntax.*`,
//!   no `key.*`, no `value.form` and no `value.unknown` fault, and each
//!   reject says the code and `line:col` the reader gives;
//! - every `toml` block of the page is read by the reader of its schema,
//!   and one after `<!-- planned -->` is refused;
//! - the key names of the grammar equal the readers' constants;
//! - random files of the grammar read without such a fault;
//! - a planned block of the file grammar differs from the shipped one,
//!   and the reader sides with the shipped one, so a mark cannot outlive
//!   what it labels.
//!
//! Tested, not proved: reading is not decision logic.
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use writfold_kb::vocab::{decl, decl_field, decl_invariants, decl_life};
use writfold_sources::diag::Report;

#[path = "vocab_grammar/ebnf.rs"]
mod ebnf;
#[path = "vocab_grammar/ebnf_parse.rs"]
mod ebnf_parse;
#[path = "vocab_grammar/ebnf_sample.rs"]
mod ebnf_sample;
#[path = "vocab_grammar/lex.rs"]
mod lex;
#[path = "vocab_grammar/sentences.rs"]
mod sentences;

use ebnf::{E, Grammar};
use ebnf_sample::Rng;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const PLANNED: &str = "<!-- planned -->";
/// The file rules and the key that holds a file's name.
const ROOTS: [(&str, &str, &str); 3] = [
    ("kinds", "KindFile", "kind"),
    ("relations", "RelationFile", "relation"),
    ("lifecycles", "LifecycleFile", "lifecycle"),
];
/// Planned blocks that are not about the three files. None is left: the
/// query string (`Where`) shipped in v0.6.0-dev.49 (#311).
const OTHER_PLANNED: [&str; 0] = [];

struct Block {
    planned: bool,
    text: String,
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn blocks(page: &str, lang: &str) -> Vec<Block> {
    let mut out = Vec::new();
    let mut open: Option<Block> = None;
    let mut before = "";
    for line in page.lines() {
        match open.take() {
            Some(b) if line.trim_end() == "```" => {
                out.push(b);
                before = "";
            }
            Some(mut b) => {
                b.text.push_str(line);
                b.text.push('\n');
                open = Some(b);
            }
            None if line.trim_end() == format!("```{lang}") => {
                open = Some(Block {
                    planned: before == PLANNED,
                    text: String::new(),
                });
            }
            None if !line.trim().is_empty() => before = line.trim(),
            None => {}
        }
    }
    out
}

fn page() -> TestResult<String> {
    Ok(std::fs::read_to_string(
        root().join("docs/writfold/vocabulary-grammar.md"),
    )?)
}

/// The grammar of the page: the shipped blocks, or the shipped blocks and
/// then the planned ones, which replace what they redefine.
fn grammar(page: &str, planned: bool) -> Result<Grammar, String> {
    let all = blocks(page, "ebnf");
    let (late, now): (Vec<Block>, Vec<Block>) = all.into_iter().partition(|b| b.planned);
    let texts: Vec<String> = now
        .into_iter()
        .chain(late.into_iter().filter(|_| planned))
        .map(|b| b.text)
        .collect();
    Grammar::new(&texts)
}

fn read(root: &str, stem: &str, text: &str) -> Result<(), Report> {
    match root {
        "KindFile" => decl::kind(text, stem, "f.toml").map(drop),
        "RelationFile" => decl::relation(text, stem, "f.toml").map(drop),
        _ => decl_life::lifecycle(text, stem, "f.toml").map(drop),
    }
}

/// The faults the grammar speaks for: a key or a value that is not of its
/// form (`syntax.*`, `key.*`, `value.form`, and `value.unknown`, a word
/// that is not one of the words the grammar lists).
fn grammatical(code: &str) -> bool {
    code.starts_with("syntax.")
        || code.starts_with("key.")
        || code == "value.form"
        || code == "value.unknown"
}

fn codes(r: &Result<(), Report>) -> Vec<(String, u32, u32)> {
    match r {
        Ok(()) => Vec::new(),
        Err(rep) => rep
            .diagnostics
            .iter()
            .map(|d| {
                (
                    d.code.to_owned(),
                    d.at.map_or(0, |a| a.line),
                    d.at.map_or(0, |a| a.col),
                )
            })
            .collect(),
    }
}

fn files(dir: &Path) -> TestResult<Vec<PathBuf>> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "toml"))
        .collect();
    out.sort();
    Ok(out)
}

fn corpus() -> PathBuf {
    root().join("fixtures/vocabulary-grammar")
}

#[test]
fn the_corpus_is_read_as_the_page_says() -> TestResult {
    let g = grammar(&page()?, false)?;
    let mut wrong = Vec::new();
    let mut seen = 0;
    for (dir, rule, _) in ROOTS {
        for path in files(&corpus().join("accept").join(dir))? {
            seen += 1;
            let text = std::fs::read_to_string(&path)?;
            let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            let got = codes(&read(rule, stem, &text));
            if !got.is_empty() || !lex::accepts(&g, rule, &text) {
                wrong.push(format!(
                    "{}: accepted, reader {got:?}, grammar {}",
                    path.display(),
                    lex::accepts(&g, rule, &text)
                ));
            }
        }
        for path in files(&corpus().join("reject").join(dir))? {
            seen += 1;
            let text = std::fs::read_to_string(&path)?;
            let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            let want = std::fs::read_to_string(path.with_extension("expect"))?;
            let want: Vec<&str> = want.split_whitespace().collect();
            let got = codes(&read(rule, stem, &text));
            let spot = |c: &(String, u32, u32)| format!("{} {}:{}", c.0, c.1, c.2);
            if !got.iter().any(|c| spot(c) == want.join(" ")) {
                wrong.push(format!(
                    "{}: expected {want:?}, reader {got:?}",
                    path.display()
                ));
            }
            let code = want.first().copied().unwrap_or("");
            if lex::accepts(&g, rule, &text) == grammatical(code) {
                wrong.push(format!(
                    "{}: {code} and the grammar disagree",
                    path.display()
                ));
            }
        }
    }
    assert!(seen >= 40, "only {seen} corpus files");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    Ok(())
}

#[test]
fn every_block_reads_and_every_name_is_defined() -> TestResult {
    let g = grammar(&page()?, true)?;
    let mut missing = BTreeSet::new();
    for e in g.rules.values() {
        names(e, &mut missing);
    }
    missing.retain(|n| !g.rules.contains_key(n) && n != "Sp");
    assert!(missing.is_empty(), "undefined: {missing:?}");
    Ok(())
}

fn names(e: &E, out: &mut BTreeSet<String>) {
    match e {
        E::Alt(v) | E::Seq(v) => v.iter().for_each(|x| names(x, out)),
        E::Rep(x, _) | E::Sem(x) => names(x, out),
        E::Diff(a, b) => {
            names(a, out);
            names(b, out);
        }
        E::Ref(n) => {
            out.insert(n.clone());
        }
        E::Lit(_) | E::Class(..) | E::Eof => {}
    }
}

fn alt_keys(g: &Grammar, rule: &str) -> BTreeSet<String> {
    match g.rules.get(rule) {
        Some(E::Alt(v)) => v
            .iter()
            .filter_map(|a| sentences::key_of(a).map(str::to_owned))
            .collect(),
        _ => BTreeSet::new(),
    }
}

#[test]
fn the_key_names_of_the_page_are_the_readers() -> TestResult {
    let g = grammar(&page()?, false)?;
    let pairs: [(&str, &[&str]); 5] = [
        ("KindKey", &decl::KIND_KEYS),
        ("RelationKey", &decl::RELATION_KEYS),
        ("LifeKey", &decl_life::KEYS),
        ("FieldLine", &decl_field::KEYS),
        ("InvariantLine", &decl_invariants::KEYS),
    ];
    for (rule, keys) in pairs {
        let want: BTreeSet<String> = keys.iter().map(|k| (*k).to_owned()).collect();
        assert_eq!(alt_keys(&g, rule), want, "{rule}");
    }
    Ok(())
}

/// What a schema's block is read by: the name key it holds.
fn schema_of(text: &str) -> Option<(&'static str, String)> {
    let value = |key: &str| {
        let line = text
            .lines()
            .find(|l| l.starts_with(&format!("{key} = \"")))?;
        Some(line.split('"').nth(1)?.to_owned())
    };
    match value("schema")?.as_str() {
        "writfold-asset-kind/1" => Some(("KindFile", value("kind")?)),
        "writfold-relation/1" => Some(("RelationFile", value("relation")?)),
        "writfold-lifecycle/1" => Some(("LifecycleFile", value("lifecycle")?)),
        _ => None,
    }
}

fn toml_blocks(page: &str) -> Vec<String> {
    let mut wrong = Vec::new();
    for b in blocks(page, "toml") {
        let Some((rule, stem)) = schema_of(&b.text) else {
            wrong.push(format!(
                "a toml block of no vocabulary schema: {:?}",
                b.text.lines().next()
            ));
            continue;
        };
        let ok = read(rule, &stem, &b.text).is_ok();
        if ok == b.planned {
            wrong.push(format!("{stem}: planned {} and read {ok}", b.planned));
        }
    }
    wrong
}

#[test]
fn every_toml_block_is_read_by_its_reader() -> TestResult {
    let wrong = toml_blocks(&page()?);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let sample = "```toml\nschema = \"writfold-relation/1\"\nrelation = \"r\"\ndescription = \"d\"\n```\n\n<!-- planned -->\n```toml\nschema = \"writfold-relation/1\"\nrelation = \"r\"\n```\n";
    assert!(toml_blocks(sample).is_empty());
    let unmarked = sample.replace(PLANNED, "");
    assert_eq!(toml_blocks(&unmarked).len(), 1);
    Ok(())
}

fn random_files(g: &Grammar, rule: &str, name: &str, seed: u64, n: usize) -> Vec<(String, String)> {
    let mut rng = Rng(seed);
    let mut out = Vec::new();
    for i in 0..n {
        let stem = format!("s{}-{}", i, rng.below(10));
        out.push((
            stem.clone(),
            sentences::file(g, rule, name, &stem, &mut rng),
        ));
    }
    out
}

#[test]
fn random_files_of_the_grammar_read_without_a_grammatical_fault() -> TestResult {
    let g = grammar(&page()?, false)?;
    for (_, rule, name) in ROOTS {
        let (mut accepted, mut clean) = (0, 0);
        for (stem, text) in random_files(&g, rule, name, 0x9e37_79b9_7f4a_7c15, 400) {
            if !lex::accepts(&g, rule, &text) {
                continue;
            }
            accepted += 1;
            let got = codes(&read(rule, &stem, &text));
            if let Some(bad) = got.iter().find(|c| grammatical(&c.0)) {
                return Err(format!(
                    "{rule}: the grammar accepts, the reader says {bad:?}:\n{text}"
                )
                .into());
            }
            clean += usize::from(got.is_empty());
        }
        assert!(
            accepted >= 100,
            "{rule}: only {accepted} files of the grammar"
        );
        assert!(clean >= 20, "{rule}: only {clean} read clean");
    }
    Ok(())
}

fn defined(block: &str) -> Vec<String> {
    ebnf_parse::rules(block)
        .map(|r| r.into_iter().map(|x| x.0).collect())
        .unwrap_or_default()
}

#[test]
fn a_planned_block_is_still_planned() -> TestResult {
    let page = page()?;
    let (shipped, all) = (grammar(&page, false)?, grammar(&page, true)?);
    let reach = all.reachable(&["KindFile", "RelationFile", "LifecycleFile"]);
    let mut planned = 0;
    for b in blocks(&page, "ebnf").into_iter().filter(|b| b.planned) {
        planned += 1;
        let names = defined(&b.text);
        if !names.iter().any(|n| reach.contains(n)) {
            assert!(
                names.iter().any(|n| OTHER_PLANNED.contains(&n.as_str())),
                "a planned block nothing holds: {names:?}"
            );
            continue;
        }
        let mut witnesses = 0;
        for (_, rule, name) in ROOTS {
            let (g, other) = (&all, &shipped);
            for (g, other, onto) in [(g, other, true), (other, g, false)] {
                for (stem, text) in random_files(g, rule, name, 0x1234_5678_9abc_def1, 400) {
                    if !lex::accepts(g, rule, &text) || lex::accepts(other, rule, &text) {
                        continue;
                    }
                    let faulty = codes(&read(rule, &stem, &text))
                        .iter()
                        .any(|c| grammatical(&c.0));
                    assert_eq!(
                        faulty,
                        onto,
                        "{rule}, planned {names:?}, read {}:\n{text}",
                        if onto { "clean" } else { "refused" }
                    );
                    witnesses += 1;
                }
            }
        }
        assert!(
            witnesses > 0,
            "planned block {names:?} reads the same as the shipped one"
        );
    }
    assert!(planned > 0);
    Ok(())
}
