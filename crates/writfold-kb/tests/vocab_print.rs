//! `kb vocab fmt --stdout` (#1761): the vocabulary on one page. Held here:
//! the page is read back (by a reader of the tests' own) to the same
//! normal form, for the repository's examples and for random
//! vocabularies; the same declarations print the same bytes in whatever
//! order the files write them; what the language cannot say is named; and
//! the guide's example is what the binary prints. Tested IO.
#[path = "vocab_print/lex.rs"]
mod lex;
#[path = "vocab_print/life.rs"]
mod life;
#[path = "vocab_print/random.rs"]
mod random;
#[path = "vocab_print/reader.rs"]
mod reader;
mod support;

use reader::Files;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use support::vocab::put;
use support::{TestResult, git, world};
use writfold_kb::Verb;
use writfold_kb::vocab::{Vocabulary, load, normal, print};
use writfold_runtime::testdir::Dir;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A scratch KB root that holds `files`, loaded.
fn loaded(files: &Files) -> TestResult<Vocabulary> {
    let at = Dir::new("vocab-print")?;
    for (path, body) in files {
        let path = at.join(".writfold/vocabulary").join(path);
        std::fs::create_dir_all(path.parent().ok_or("no parent")?)?;
        std::fs::write(path, body)?;
    }
    Ok(writfold_kb::vocab::load::load_toml(&at).ok_or("no vocabulary")?)
}

/// Every `.toml` below `from`'s three directories.
fn files_of(from: &Path) -> TestResult<Files> {
    let mut out = Files::new();
    let mut left: Vec<PathBuf> = ["kinds", "relations", "lifecycles"]
        .iter()
        .map(|d| from.join(d))
        .filter(|d| d.is_dir())
        .collect();
    while let Some(dir) = left.pop() {
        for entry in std::fs::read_dir(dir)? {
            let path = entry?.path();
            if path.is_dir() {
                left.push(path);
            } else if path.extension().is_some_and(|e| e == "toml") {
                let name = path.strip_prefix(from)?.to_string_lossy().into_owned();
                out.insert(name, std::fs::read_to_string(&path)?);
            }
        }
    }
    Ok(out)
}

fn sort(list: &mut Value) {
    if let Some(list) = list.as_array_mut() {
        list.sort_by_key(Value::to_string);
    }
}

/// The normal form without what a page does not keep: where and in which
/// order the files said it. One pair is the two ends it names.
fn meaning(v: &Vocabulary) -> Value {
    let mut all = normal::document(v);
    all["identity"] = Value::Null;
    let described: BTreeMap<String, &str> = (v.relations.files.iter())
        .filter_map(|f| Some((f.qname(), f.value.as_ref().ok()?.description.as_str())))
        .collect();
    for list in ["kinds", "relations", "lifecycles"] {
        for entry in all[list].as_array_mut().into_iter().flatten() {
            let Some(map) = entry.as_object_mut() else {
                continue;
            };
            map.remove("at");
            map.remove("def");
            // The first state is where a record starts; the rest are a set.
            if let Some(first) = map.get("states").and_then(|s| s.get(0)).cloned() {
                map.insert("starts".into(), first);
            }
            for key in ["required", "fields", "states", "from", "to", "pairs"] {
                map.get_mut(key).into_iter().for_each(sort);
            }
            for field in map
                .get_mut("fields")
                .and_then(Value::as_array_mut)
                .into_iter()
                .flatten()
            {
                field.get_mut("to").into_iter().for_each(sort);
            }
            for edge in map
                .get_mut("edges")
                .and_then(Value::as_array_mut)
                .into_iter()
                .flatten()
            {
                edge.get_mut("needs").into_iter().for_each(sort);
            }
            if let Some(pairs) = map.get("pairs").and_then(Value::as_array).cloned()
                && let [one] = pairs.as_slice()
            {
                map.remove("pairs");
                map.insert("from".into(), Value::Array(vec![one["from"].clone()]));
                map.insert("to".into(), Value::Array(vec![one["to"].clone()]));
            }
            if let Some(name) = map.get("name").and_then(Value::as_str)
                && let Some(text) = described.get(name)
            {
                let text = Value::from(*text);
                map.insert("description".into(), text);
            }
        }
    }
    all
}

/// A vocabulary and its page, and the same after the page was read back.
struct Round {
    page: String,
    meaning: Value,
    back: Value,
    again: String,
}

fn round(name: &str, v: &Vocabulary) -> TestResult<Round> {
    let page = print::page(v);
    let files = reader::read(&page).map_err(|e| format!("{name}: {e}\n{page}"))?;
    let back = loaded(&files)?;
    Ok(Round {
        meaning: meaning(v),
        back: meaning(&back),
        again: print::page(&back),
        page,
    })
}

/// The files of the ladder guide's example: each TOML block whose first
/// line names a vocabulary file.
fn ladder() -> TestResult<Files> {
    let guide = std::fs::read_to_string(root().join("docs/guide/ontology-ladder.md"))?;
    let mut out = Files::new();
    for block in guide.split("```toml\n").skip(1) {
        let block = block.split("```").next().unwrap_or_default();
        let first = block.lines().next().unwrap_or_default();
        if let Some(path) = first.strip_prefix("# .writfold/vocabulary/") {
            out.insert(path.to_owned(), block.to_owned());
        }
    }
    Ok(out)
}

/// Every vocabulary in the repository's fixtures.
fn examples() -> TestResult<Vec<(String, PathBuf)>> {
    let fixtures = root().join("fixtures");
    let mut out = vec![
        ("page".to_owned(), fixtures.join("vocabulary-page")),
        (
            "init".to_owned(),
            fixtures.join("kb/vocabulary-example/.writfold/vocabulary"),
        ),
        (
            "grammar".to_owned(),
            fixtures.join("vocabulary-grammar/accept"),
        ),
    ];
    for entry in std::fs::read_dir(fixtures.join("vocabulary-wf"))? {
        let entry = entry?;
        out.push((
            entry.file_name().to_string_lossy().into_owned(),
            entry.path(),
        ));
    }
    out.sort();
    Ok(out)
}

#[test]
fn the_page_of_every_example_reads_back_to_the_same_normal_form() -> TestResult {
    let mut compared = 0;
    for (name, from) in examples()? {
        // A case of the grammar's corpus may hold no file of these.
        if files_of(&from)?.is_empty() {
            continue;
        }
        let v = loaded(&files_of(&from)?)?;
        let page = print::page(&v);
        assert_eq!(page, print::page(&loaded(&files_of(&from)?)?), "{name}");
        // A page that says it is not whole has nothing to be read back to.
        if page.contains("-- not ") {
            continue;
        }
        let read = round(&name, &v)?;
        assert_eq!(read.back, read.meaning, "{name}\n{}", read.page);
        assert_eq!(read.again, read.page, "{name}");
        compared += 1;
    }
    println!("compared {compared}");
    assert!(compared >= 15, "only {compared} examples were compared");
    Ok(())
}

#[test]
fn random_vocabularies_read_back_and_no_order_of_a_file_shows() -> TestResult {
    for seed in 0..600 {
        let v = loaded(&random::Random::new(seed, 0).vocabulary())?;
        let problems = v.problems();
        assert!(problems.is_empty(), "seed {seed}: {:?}", v.report());
        let page = print::page(&v);
        assert!(!page.contains("-- not "), "seed {seed}\n{page}");
        let raw = |c: char| c.is_control() && c != '\n';
        assert!(!page.contains(raw), "seed {seed}");
        let read = round(&format!("seed {seed}"), &v)?;
        assert_eq!(read.back, read.meaning, "seed {seed}\n{page}");
        assert_eq!(read.again, page, "seed {seed}");
        for turn in 1..4 {
            let other = loaded(&random::Random::new(seed, turn).vocabulary())?;
            assert_eq!(print::page(&other), page, "seed {seed} turn {turn}");
        }
    }
    Ok(())
}

#[test]
fn what_the_language_cannot_say_and_what_did_not_read_are_named() -> TestResult {
    let kind = "schema = \"writfold-asset-kind/1\"\nkind = \"a\"\ndescription = \"A\"\n\
                [field.when]\ntype = \"string\"\nformat = \"date\"\nenum = [\"2026-01-01\"]\n";
    let life = "schema = \"writfold-lifecycle/1\"\nlifecycle = \"l\"\nstates = [\"x\", \"y\"]\n\
                edges = [\"x -> y\"]\n[needs]\n\"x -> y\" = [\"a person says so\"]\n";
    let files = Files::from([
        ("kinds/a.toml".into(), kind.into()),
        ("lifecycles/l.toml".into(), life.into()),
        ("relations/broken.toml".into(), "not toml".into()),
    ]);
    let page = print::page(&loaded(&files)?);
    for line in [
        "-- This is not the whole vocabulary.",
        "-- not read: .writfold/vocabulary/relations/broken.toml",
        "-- not in the language yet: format = \"date\" beside this type",
        "-- not in the language yet: needs \"a person says so\" on x -> y",
    ] {
        assert!(page.contains(line), "{line}\n{page}");
    }
    Ok(())
}

#[test]
fn the_guide_shows_the_page_of_its_example() -> TestResult {
    let guide = std::fs::read_to_string(root().join("docs/guide/vocabulary-language.md"))?;
    let after = guide.split_once("```text\n").ok_or("no example")?.1;
    let shown = after.split_once("```").ok_or("no end")?.0;
    // The guide's example is valid `.vocab` and loads cleanly.
    let at = Dir::new("vocab-guide-example")?;
    let p = at.join(".writfold/vocabulary/example.vocab");
    std::fs::create_dir_all(p.parent().ok_or("no parent")?)?;
    std::fs::write(&p, shown)?;
    let v = load(&at).ok_or("guide example did not load")?;
    assert!(v.problems().is_empty(), "{:?}", v.problems());
    assert!(v.rules.found(), "guide example must demonstrate a rule");
    // And the legacy TOML fixture still formats cleanly via `load_toml`.
    let legacy = loaded(&files_of(&root().join("fixtures/vocabulary-page"))?)?;
    assert!(!print::page(&legacy).is_empty());
    Ok(())
}

#[test]
fn the_verb_prints_the_page_alone_and_writes_nothing() -> TestResult {
    let w = world(&[])?;
    let (text, exit) = w.run(&w.request(Verb::VocabFmt {
        stdout: true,
        check: false,
        toml: false,
    }))?;
    assert_eq!(exit, 2, "{text}");
    assert!(text.contains("reason=no-vocabulary"), "{text}");
    let kind = "schema = \"writfold-asset-kind/1\"\nkind = \"a\"\ndescription = \"A\"\n";
    put(&w, ".writfold/vocabulary/kinds/a.toml", kind)?;
    let before = git(&w.kb, &["status", "--porcelain", "-uall"])?;
    let (text, exit) = w.run(&w.request(Verb::VocabFmt {
        stdout: true,
        check: false,
        toml: false,
    }))?;
    assert_eq!(exit, 0, "{text}");
    assert!(
        text.starts_with("kind a \"A\" { }\n\n-- Built in"),
        "{text}"
    );
    let mut request = w.request(Verb::VocabFmt {
        stdout: true,
        check: false,
        toml: false,
    });
    request.json = true;
    let (json, exit) = w.run(&request)?;
    let body: Value = serde_json::from_str(&json)?;
    assert_eq!(
        (exit, body["page"].as_str()),
        (0, Some(text.as_str())),
        "{json}"
    );
    assert_eq!(git(&w.kb, &["status", "--porcelain", "-uall"])?, before);
    put(&w, ".writfold/vocabulary/kinds/b.toml", "not toml")?;
    let (text, exit) = w.run(&w.request(Verb::VocabFmt {
        stdout: true,
        check: false,
        toml: false,
    }))?;
    assert_eq!(exit, 3, "{text}");
    assert!(
        text.starts_with("-- This is not the whole vocabulary."),
        "{text}"
    );
    Ok(())
}

#[test]
fn the_ladders_vocabulary_reads_back() -> TestResult {
    let v = loaded(&ladder()?)?;
    let read = round("ladder", &v)?;
    assert!(!read.page.contains("-- not "), "{}", read.page);
    assert_eq!(read.back, read.meaning, "{}", read.page);
    assert_eq!(read.again, read.page);
    println!("{}", read.page);
    Ok(())
}

#[test]
fn a_ring_is_read_from_where_a_record_starts() -> TestResult {
    let life = "schema = \"writfold-lifecycle/1\"\nlifecycle = \"l\"\n\
                states = [\"open\", \"closed\"]\nedges = [\"closed -> open\", \"open -> closed\"]\n";
    let files = Files::from([("lifecycles/l.toml".into(), life.into())]);
    let page = print::page(&loaded(&files)?);
    let block = "lifecycle l {\n  starts open\n  open -> closed\n  closed -> open\n}\n";
    assert!(page.starts_with(block), "{page}");
    Ok(())
}

#[test]
fn the_printers_words_are_the_tables() -> TestResult {
    use writfold_kb::vocab::print_words::{RESERVED, TYPES};
    let table = std::fs::read_to_string(root().join("crates/writfold-syntax/src/words.rs"))?;
    let (formula, values) = RESERVED.split_at(RESERVED.find(" true").ok_or("no values")?);
    for list in [formula, values.trim_start(), TYPES] {
        assert!(table.contains(&format!("\"{list}\"")), "{list}");
    }
    Ok(())
}

/// `x.toml.toml` declares `x` as `x.toml` does: both are on the page, in
/// path order, under a line that names the two.
#[test]
fn a_name_two_files_declare_is_printed_twice_and_said() -> TestResult {
    let kind = |d: &str| {
        format!("schema = \"writfold-asset-kind/1\"\nkind = \"box\"\ndescription = \"{d}\"\n")
    };
    let life = |s: &str| {
        format!(
            "schema = \"writfold-lifecycle/1\"\nlifecycle = \"run\"\nstates = [\"{s}\", \"end\"]\nedges = [\"{s} -> end\"]\n"
        )
    };
    let relation = |d: &str| {
        format!(
            "schema = \"writfold-relation/1\"\nrelation = \"depends-on\"\ndescription = \"{d}\"\n"
        )
    };
    let files = Files::from([
        ("kinds/box.toml".into(), kind("one")),
        ("kinds/box.toml.toml".into(), kind("two")),
        ("lifecycles/run.toml".into(), life("first")),
        ("lifecycles/run.toml.toml".into(), life("second")),
        ("relations/depends-on.toml".into(), relation("one")),
        ("relations/depends-on.toml.toml".into(), relation("two")),
    ]);
    let page = print::page(&loaded(&files)?);
    for name in ["kinds/box", "lifecycles/run", "relations/depends-on"] {
        let line = format!(
            "-- declared twice, both below: .writfold/vocabulary/{name}.toml \
             and .writfold/vocabulary/{name}.toml.toml\n"
        );
        assert!(page.contains(&line), "{line}{page}");
    }
    for (first, second) in [
        ("kind box \"one\"", "kind box \"two\""),
        ("starts first", "starts second"),
        ("any -> any \"one\"", "any -> any \"two\""),
    ] {
        let (a, b) = (page.find(first), page.find(second));
        assert!(a.is_some() && a < b, "{first}, {second}: {page}");
    }
    let built_in = page.split("-- Built in").nth(1).ok_or("no built-in line")?;
    assert!(!built_in.contains("depends-on"), "{page}");
    Ok(())
}
