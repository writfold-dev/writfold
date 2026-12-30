use super::*;
use crate::snapshot::check::CheckCounts;
use writfold_core::crawl::{Stop, Verdict};

const HANDED: &str = include_str!("../../tests/data/snapshot-handed.json");
const FETCHED: &str = include_str!("../../tests/data/snapshot-fetched.json");
const REPORT_V2: &str = include_str!("../../tests/data/crawl-report-v2.json");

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
        assert!(Snapshot::parse_strict(golden.as_bytes()).is_ok());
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
        confirmed: None,
    });
    assert_eq!(r.to_bytes(), FETCHED.as_bytes());
}

#[test]
fn confirmations_name_parse_and_validate() {
    let name = confirmation_name("body.html", "2026-12-26T15:00:00Z");
    assert_eq!(
        name.as_deref(),
        Some("body.html.20261226T150000Z.snapshot.json")
    );
    assert_eq!(
        confirmation_name("../body.html", "2026-12-26T15:00:00Z"),
        None
    );
    let parsed = parse_record_name("body.html.20261226T150000Z.snapshot.json");
    assert_eq!(
        parsed,
        Some(RecordFile::Confirmation {
            file: "body.html",
            stamp: "20261226T150000Z",
            taken: crate::instant::parse("2026-12-26T15:00:00Z").unwrap_or_default(),
        })
    );
    assert_eq!(
        parse_record_name("body.html.snapshot.json"),
        Some(RecordFile::First("body.html"))
    );
    assert_eq!(
        parse_record_name("page.20261226T150000Z.snapshot.json").map(RecordFile::file),
        Some("page")
    );

    let mut r = Snapshot::new(
        "body.html",
        &sha(),
        12,
        "web",
        "https://example.org/spec/v2",
        "2026-12-26T15:00:00Z",
    );
    r.fetch = Some(Fetch {
        media_type: Some("text/html".into()),
        etag: Some("\"a1\"".into()),
        last_modified: None,
        confirmed: Some("not-modified".into()),
    });
    let bytes = r.to_bytes();
    assert_eq!(Snapshot::parse_strict(&bytes).ok(), Some(r.clone()));
    let now = crate::instant::parse("2026-12-26T15:00:00Z").unwrap_or_default();
    assert_eq!(
        r.taken_for_record("body.html.20261226T150000Z.snapshot.json", now),
        Ok(now)
    );
    assert_eq!(
        r.taken_for_record("body.html.20261226T140000Z.snapshot.json", now),
        Err(NotTaken::OtherFile)
    );
    assert_eq!(
        r.taken_for_record("body.html.20261226T150000Z.snapshot.json", now - 1),
        Err(NotTaken::Ahead)
    );
}

#[test]
fn strict_snapshot_refuses_unknown_keys_and_bad_tool_or_fetch() {
    let bad_top = FETCHED.replace("\"by\":", "\"cookie\": \"s\", \"by\":");
    assert!(Snapshot::parse_strict(bad_top.as_bytes()).is_err());
    let bad_fetch = FETCHED.replace("\"etag\":", "\"authorization\": \"x\", \"etag\":");
    assert!(Snapshot::parse_strict(bad_fetch.as_bytes()).is_err());
    let bad_confirmed = FETCHED.replace("\"etag\":", "\"confirmed\": \"guessed\", \"etag\":");
    assert!(Snapshot::parse_strict(bad_confirmed.as_bytes()).is_err());
    let bad_tool = FETCHED.replace("\"by\":", "\"tool\": [1, 2], \"by\":");
    assert!(Snapshot::parse_strict(bad_tool.as_bytes()).is_err());
    let good_tool = FETCHED.replace("\"by\":", "\"tool\": {\"k\": 1}, \"by\":");
    assert!(Snapshot::parse_strict(good_tool.as_bytes()).is_ok());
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
fn report_v2_golden_round_trips_and_rejects_unknown_fields() {
    let parsed = Report::parse(REPORT_V2.as_bytes());
    assert!(parsed.is_ok(), "{parsed:?}");
    let report = parsed.unwrap_or_else(|_| {
        Report::new(
            ReportMeta {
                by: String::new(),
                config: None,
                started: String::new(),
                ended: String::new(),
                stop: Stop::Done,
                claimed: Verdict::Whole,
            },
            Vec::new(),
            Vec::new(),
            Vec::new(),
        )
    });
    assert_eq!(report.to_bytes(), REPORT_V2.as_bytes());
    assert_eq!(
        report_name(&report.started, "sha256:6b1f03aadeadbeef").as_deref(),
        Some("20261226T090000Z-6b1f03aa.json")
    );
    assert_eq!(
        parse_report_name("20261226T090000Z-6b1f03aa.json"),
        crate::instant::parse("2026-12-26T09:00:00Z")
    );
    assert_eq!(
        parse_report_name("20261226T090000Z.json"),
        crate::instant::parse("2026-12-26T09:00:00Z")
    );
    assert_eq!(parse_report_name("report.json"), None);
    assert_eq!(parse_report_name("20261226T090000Z-.json"), None);
    assert_eq!(parse_report_name("20261226T090000Z_extra.json"), None);

    let unknown = REPORT_V2.replace("\"stop\":", "\"extra\": 1, \"stop\":");
    assert!(Report::parse(unknown.as_bytes()).is_err());
    let bad_tool = REPORT_V2.replace("{\n    \"notes\": \"golden border report\"\n  }", "\"str\"");
    assert!(Report::parse(bad_tool.as_bytes()).is_err());
    let v1 = REPORT_V2.replace("writfold-crawl-report/2", "writfold-crawl-report/1");
    assert!(Report::parse(v1.as_bytes()).is_err());
}

#[test]
fn owed_list_and_check_report_round_trip() {
    let text = "web https://example.org/spec/v2\nticket TCK-12\n";
    let list = OwedList::parse(text);
    assert!(list.is_ok(), "{list:?}");
    let list = list.unwrap_or_default();
    assert_eq!(list.keys.len(), 2);
    assert_eq!(list.to_bytes(), text.as_bytes());
    assert!(OwedList::parse("web https://Example.org/spec/v2\n").is_err());
    assert!(OwedList::parse("web https://me:secret@example.org/\n").is_err());
    let err = OwedList::parse("web https://me:secret@example.org/\n")
        .err()
        .map(|e| e.to_string())
        .unwrap_or_default();
    assert!(!err.contains("secret"), "{err}");
    assert!(OwedList::parse("web https://example.org/a\nweb https://example.org/a\n").is_err());

    let check = CheckReport::new(
        CheckMeta {
            store: "crawl-store".into(),
            rev: "4be03f7897b60000000000000000000000000000".into(),
            report: "crawl/reports/20261226T090000Z-6b1f03aa.json".into(),
            report_sha256: sha(),
            owed_sha256: sha(),
            checked_at: "2026-12-26T09:05:00Z".into(),
            handin: "whole".into(),
            claimed: "whole".into(),
            stop: "done".into(),
        },
        CheckCounts {
            owed: 10_000,
            answered: 10_000,
            ..CheckCounts::default()
        },
    );
    let bytes = check.to_bytes();
    assert!(bytes.len() < 1024, "check.json must stay under 1 KiB");
    assert_eq!(CheckReport::parse(&bytes).ok(), Some(check));
}
