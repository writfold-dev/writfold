//! The strict TOML subset reader shared by the KB and the crawler
//! (`writfold_sources::defs`), on the shapes the crawler's config takes.
use writfold_sources::defs::{Check, Dialect, Field};

const CONFIG: &str = "schema = \"writfold-crawl/1\"\nallow = [\"https://example.org\"]\n\n[seed.spec]\nurl = \"https://example.org/spec/v2\"\nttl = \"7d\"\n\n[seed.limits]\nurl = \"https://example.org/limits\"\n";

fn check(text: &str) -> Check<'_> {
    Check::read_in("crawl.toml", text, "a crawl config", Dialect::Tables)
}

#[test]
fn seed_tables_are_read_with_their_entries_in_order() {
    let mut c = check(CONFIG);
    let names: Vec<String> = c.doc.tables.iter().map(|t| t.name()).collect();
    assert_eq!(names, ["seed.spec", "seed.limits"]);
    assert!(matches!(c.text("schema"), Field::Got(t) if t.str() == "writfold-crawl/1"));
    assert_eq!(
        c.within(0, "a seed", |c| c.text("ttl").got().map(|t| t.value.text)),
        Some(Some("7d".to_owned()))
    );
    assert_eq!(c.sink.errors(), 0);
}

#[test]
fn an_array_of_tables_is_refused_at_its_header() {
    let c = check("[[seed]]\nurl = \"https://example.org/\"\n");
    let first = c.sink.found.first();
    assert_eq!(first.map(|d| d.code), Some("syntax.subset"));
    assert_eq!(first.and_then(|d| d.at).map(|a| a.line), Some(1));
}

#[test]
fn a_table_given_twice_or_named_like_a_value_is_reported() {
    let twice = check("[seed.a]\nurl = \"x\"\n[seed.a]\nurl = \"y\"\n");
    assert_eq!(twice.sink.found.first().map(|d| d.code), Some("key.twice"));
    let value = check("seed = \"x\"\n[seed.a]\n");
    assert_eq!(value.sink.found.first().map(|d| d.code), Some("key.type"));
}

#[test]
fn a_flat_file_refuses_tables() {
    let c = Check::read("crawl.toml", CONFIG, "a crawl config");
    assert!(c.sink.errors() > 0);
}

#[test]
fn unknown_keys_come_with_a_suggestion() {
    let mut c = check("schema = \"x\"\nalow = [\"a\"]\n");
    c.unknown_keys(&["schema", "allow"], &["schema", "allow"], "not a key");
    let why = Check::why(&c.sink.report());
    assert!(why.contains("alow") && why.contains("allow"), "{why}");
}

#[test]
fn a_wrong_type_is_reported_at_its_value() {
    let mut c = check("allow = \"https://example.org\"\n");
    assert!(matches!(c.list("allow"), Field::Bad));
    let d = c.sink.found.first();
    assert_eq!(d.map(|d| d.code), Some("key.type"));
    assert_eq!(d.and_then(|d| d.at).map(|a| (a.line, a.col)), Some((1, 9)));
}

/// The reader quotes what it could not read, so a caller that holds
/// secrets shows a syntax fault by its code and position (the crawler does).
#[test]
fn a_syntax_fault_has_a_code_and_a_position_to_show_in_place_of_its_text() {
    for bad in [
        "url = https://me:hunter2@example.org/\n",
        "url = \"https://me:hunter2@example.org/\n",
        "url = [\"https://me:hunter2@example.org/\"\n",
        "https://me:hunter2@example.org/\n",
        "[seed.\"https://me:hunter2@example.org/\n",
    ] {
        let c = check(bad);
        let first = c.sink.found.first();
        assert!(
            first.is_some_and(|d| d.code.starts_with("syntax.")),
            "{bad}"
        );
        assert_eq!(first.and_then(|d| d.at).map(|a| a.line), Some(1), "{bad}");
    }
}
