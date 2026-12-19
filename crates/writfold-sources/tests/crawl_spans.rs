//! Both the Rust citation codec and the stand-alone Python runner tests
//! read these examples. They are not external crawl conformance evidence.
use serde::Deserialize;
use writfold_sources::citations::normalize_span;

#[derive(Deserialize)]
struct Example {
    name: String,
    lines: Vec<String>,
    span: String,
}

#[test]
fn shared_span_examples_match_the_kb_codec() -> Result<(), serde_json::Error> {
    let vectors = include_str!("../../../tools/crawl-conformance/span-vectors.json");
    let examples: Vec<Example> = serde_json::from_str(vectors)?;
    assert!(!examples.is_empty());
    for example in examples {
        let lines: Vec<_> = example.lines.iter().map(String::as_str).collect();
        assert_eq!(normalize_span(&lines), example.span, "{}", example.name);
    }
    Ok(())
}
