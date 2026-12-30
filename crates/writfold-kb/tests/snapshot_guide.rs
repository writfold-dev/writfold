//! The guide's page for a second writer of snapshots (#1616, #1620) is read
//! here, so it cannot drift: its records, confirmation, owed list and
//! `writfold-crawl-report/2` with the shared types, and its store in a layout
//! of its own with `cite make` (including confirmations).
mod checklist;
mod support;

use checklist::put;
use support::{TestResult, git, world};
use writfold_kb::Verb;
use writfold_kb::write::Write;
use writfold_kb::write::cite::CiteMake;
use writfold_sources::snapshot::{OwedList, Report, Snapshot, confirmation_name, sha256_hex};

const PAGE: &str = include_str!("../../../docs/guide/snapshots.md");
const GOLDEN_V2: &str = include_str!("../../writfold-sources/tests/data/crawl-report-v2.json");

/// The fenced block after `<!-- name -->`.
fn example(name: &str) -> TestResult<String> {
    let (_, after) = PAGE
        .split_once(&format!("<!-- {name} -->\n```"))
        .ok_or("no such example")?;
    let (_, body) = after.split_once('\n').ok_or("no block")?;
    let (body, _) = body.split_once("\n```").ok_or("an open block")?;
    Ok(format!("{body}\n"))
}

#[test]
fn the_record_and_confirmation_on_the_page_are_read_and_taken() -> TestResult {
    let text = example("record")?;
    let record = Snapshot::parse_strict(text.as_bytes())?;
    let body = b"hello world\n";
    assert_eq!(record.sha256, sha256_hex(body));
    assert_eq!(record.bytes, body.len() as u64);
    assert_eq!(record.taken_beside("body.html", support::NOW), Ok(()));
    let written: serde_json::Value = serde_json::from_slice(&record.to_bytes())?;
    let shown: serde_json::Value = serde_json::from_str(&text)?;
    for (key, value) in shown.as_object().ok_or("an object")? {
        assert_eq!(written.get(key), Some(value), "{key}");
    }

    let conf_text = example("confirmation")?;
    let conf = Snapshot::parse_strict(conf_text.as_bytes())?;
    let conf_name = confirmation_name(&conf.file, &conf.taken).ok_or("conf name")?;
    assert_eq!(conf_name, "body.html.20261109T150000Z.snapshot.json");
    assert!(conf.taken_for_record(&conf_name, support::NOW).is_ok());
    assert_eq!(
        conf.fetch.as_ref().and_then(|f| f.confirmed.as_deref()),
        Some("not-modified")
    );
    Ok(())
}

#[test]
fn the_owed_list_report_and_golden_parse_strictly() -> TestResult {
    let owed_text = example("owed")?;
    let owed = OwedList::parse(&owed_text)?;
    assert_eq!(owed.keys.len(), 2);

    let report_text = example("report")?;
    let report = Report::parse(report_text.as_bytes())?;
    assert_eq!(report.outcomes.len(), 2);
    assert_eq!(report.left.len(), 1);
    assert_eq!(report.findings.len(), 1);

    let golden = Report::parse(GOLDEN_V2.as_bytes())?;
    assert_eq!(golden.to_bytes(), GOLDEN_V2.as_bytes());
    Ok(())
}

#[test]
fn every_json_example_is_one_of_the_four_tested() {
    assert_eq!(PAGE.matches("```json").count(), 4);
}

#[test]
fn cite_make_prints_the_pair_and_updates_for_a_confirmation() -> TestResult {
    let w = world(&[])?;
    let clone = w.base.join("own-store");
    std::fs::create_dir_all(&clone)?;
    git(&clone, &["init", "-q", "-b", "main"])?;
    git(&clone, &["config", "user.email", "t@example.invalid"])?;
    git(&clone, &["config", "user.name", "t"])?;
    let file = example("foreign-file")?;
    let sha = sha256_hex(file.as_bytes());
    let record = example("foreign-record")?.replace("@SHA256@", &sha);
    let parsed = Snapshot::parse_strict(record.as_bytes())?;
    assert_eq!(parsed.bytes, file.len() as u64);
    put(&clone.join(".gitattributes"), "* -text -filter\n")?;
    put(&clone.join("blobs/ab/page"), &file)?;
    put(&clone.join("blobs/ab/page.snapshot.json"), &record)?;
    git(&clone, &["add", "-A"])?;
    git(&clone, &["commit", "-q", "-m", "one look"])?;
    let url = format!("file://{}", clone.display());
    git(&clone, &["remote", "add", "origin", &url])?;
    put(
        &w.kb.join(".writfold/stores/own-store.toml"),
        &format!(
            "schema = \"writfold-store/1\"\nname = \"own-store\"\nurl = \"{url}\"\nrole = \"attached\"\npaths = [\"{}\"]\n",
            clone.display()
        ),
    )?;
    let make = CiteMake {
        repo: "own-store".into(),
        path: "blobs/ab/page".into(),
        first: 1,
        last: 1,
        ..CiteMake::default()
    };
    let (text, code) = w.run(&w.request(Verb::Write(Write::CiteMake(make.clone()))))?;
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("kind=code repo=own-store"), "{text}");
    let source = "\u{27e6}cite kind=ticket url=ABC-12 seen=2026-11-09T09:14Z\u{27e7}";
    assert!(text.contains(source), "{text}");
    assert!(PAGE.contains(source), "the page shows the pair it prints");

    // Commit a confirmation record (15:00) and a future record (2099): cite make picks 15:00.
    let conf = record
        .replace("2026-11-09T09:14:00Z", "2026-11-09T15:00:00Z")
        .replace(
            "\"tool\":",
            "\"fetch\":{\"confirmed\":\"not-modified\"},\"tool\":",
        );
    let future = record.replace("2026-11-09T09:14:00Z", "2099-01-01T00:00:00Z");
    put(
        &clone.join("blobs/ab/page.20261109T150000Z.snapshot.json"),
        &conf,
    )?;
    put(
        &clone.join("blobs/ab/page.20990101T000000Z.snapshot.json"),
        &future,
    )?;
    git(&clone, &["add", "-A"])?;
    git(&clone, &["commit", "-q", "-m", "confirm"])?;
    let (text2, code2) = w.run(&w.request(Verb::Write(Write::CiteMake(make))))?;
    assert_eq!(code2, 0, "{text2}");
    assert!(
        text2.contains("seen=2026-11-09T15:00Z"),
        "cite make must pick the newest valid confirmation: {text2}"
    );
    Ok(())
}
