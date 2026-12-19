use super::*;

const HANDED: &str = include_str!("../../tests/data/snapshot-handed.json");
const FETCHED: &str = include_str!("../../tests/data/snapshot-fetched.json");

fn sha() -> String {
    format!("9c41e07a{}", "0".repeat(56))
}

#[test]
fn golden_records_round_trip_byte_for_byte() {
    for golden in [HANDED, FETCHED] {
        let record = Snapshot::parse(golden.as_bytes());
        assert_eq!(
            record.map(|r| r.to_bytes()),
            Some(golden.as_bytes().to_vec())
        );
    }
}

#[test]
fn a_handed_record_has_neither_by_nor_fetch() {
    let mut r = Snapshot::new(
        "body.html",
        &sha(),
        18234,
        "web",
        "https://example.org/spec/v2",
        "2026-12-19T09:14:00Z",
    );
    r.run = Some("r-1".into());
    r.item = Some("g.1".into());
    assert_eq!(r.to_bytes(), HANDED.as_bytes());
    assert!(!String::from_utf8_lossy(&r.to_bytes()).contains("\"by\""));
}

#[test]
fn the_crawler_record_names_who_fetched_it() {
    let mut r = Snapshot::new(
        "body.html",
        &sha(),
        18234,
        "web",
        "https://example.org/spec/v2",
        "2026-12-19T09:14:00Z",
    );
    r.by = Some("writfold-crawl 0.6.0".into());
    r.fetch = Some(Fetch {
        media_type: Some("text/html".into()),
        etag: Some("\"a1\"".into()),
        last_modified: None,
    });
    assert_eq!(r.to_bytes(), FETCHED.as_bytes());
}

#[test]
fn an_older_reader_reads_only_schema_and_sha() {
    assert_eq!(named(FETCHED.as_bytes()).map(|s| s.len()), Some(64));
    assert_eq!(named(br#"{"schema": "other", "sha256": "ab"}"#), None);
    assert_eq!(
        named(br#"{"schema": "writfold-snapshot/1", "sha256": "ab"}"#).as_deref(),
        Some("ab")
    );
    assert!(Snapshot::parse(br#"{"schema": "writfold-snapshot/1", "sha256": "ab"}"#).is_none());
}

#[test]
fn layout_slugs_and_hashes() {
    assert_eq!(
        slug("https://Example.org/spec/v2?x=1"),
        "https-example-org-spec-v2-x-1"
    );
    assert_eq!(slug("--a--"), "a");
    assert_eq!(
        layout(
            "2026-12-19T09:14:00Z",
            "web",
            "https://example.org/spec/v2",
            "body.html",
            "9c41e07aff"
        ),
        "snapshots/2026-12-19-web-example-org-spec-v2-9c41e07a/body.html"
    );
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
}

#[test]
fn a_report_round_trips_and_counts() {
    let seed = |l: &str, o: &str| SeedReport {
        locator: l.into(),
        outcome: o.into(),
        file: None,
        sha256: None,
        seen: None,
        cite: None,
        reason: None,
    };
    let report = Report::new(
        vec![seed("a", "kept"), seed("b", "kept"), seed("c", "gone")],
        vec!["d".into()],
    );
    assert_eq!(report.counts.get("kept"), Some(&2));
    assert_eq!(Report::parse(&report.to_bytes()).ok(), Some(report));
    assert!(Report::parse(br#"{"schema": "x", "outcomes": []}"#).is_err());
}
