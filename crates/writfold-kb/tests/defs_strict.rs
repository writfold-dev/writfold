//! Text TOML 1.0 refuses is refused here too (#290, owner question 9 in
//! #320): a lone carriage return, a control character in a comment, a sign
//! in a unicode escape, and a multi-line string closed by fewer than three
//! quotes at the end of the file.
use writfold_kb::defs::{Sink, toml};
use writfold_sources::diag::Report;

fn faults(text: &str) -> Vec<String> {
    let mut sink = Sink::new("f.toml", text);
    let _ = toml::read(text, &mut sink);
    let report: Report = sink.report();
    report
        .diagnostics
        .iter()
        .map(|d| format!("{}: {}", d.code, d.message))
        .collect()
}

#[test]
fn a_sign_in_a_unicode_escape_is_refused() {
    let found = faults("a = \"\\u+041\"\n");
    assert!(
        found.iter().any(|f| f.starts_with("syntax.escape")),
        "{found:?}"
    );
    assert!(faults("a = \"\\u0041\"\n").is_empty());
}

#[test]
fn a_multi_line_string_closed_by_too_few_quotes_is_refused() {
    for text in [
        "a = \"\"\"abc\"",
        "a = \"\"\"abc\"\"",
        "a = '''abc'",
        "a = '''abc''",
    ] {
        let found = faults(text);
        assert!(!found.is_empty(), "{text:?} read");
    }
    assert!(faults("a = \"\"\"abc\"\"\"").is_empty());
}

#[test]
fn a_lone_carriage_return_is_refused() {
    for text in ["a = 1\rb = 2\n", "a = \"\"\"x\ry\"\"\"\n"] {
        let found = faults(text);
        assert!(!found.is_empty(), "{text:?} read");
    }
    assert!(faults("a = 1\r\nb = 2\r\n").is_empty());
}

#[test]
fn a_control_character_in_a_comment_is_refused() {
    let found = faults("a = 1 # bell \u{7}\n");
    assert!(!found.is_empty(), "{found:?}");
    assert!(faults("a = 1 # tab\there\n").is_empty());
}

#[test]
fn a_final_state_listed_twice_is_refused() -> Result<(), String> {
    let text = "schema = \"writfold-lifecycle/1\"\nlifecycle = \"svc\"\nstates = [\"active\", \"retired\"]\nedges = [\"active -> retired\"]\nfinal = [\"retired\", \"retired\"]\n";
    let Err(report) = writfold_kb::vocab::decl_life::lifecycle(text, "svc", "svc.toml") else {
        return Err("a doubled final state read".into());
    };
    let codes: Vec<&str> = report.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(codes, ["value.twice"], "{report:?}");
    Ok(())
}
