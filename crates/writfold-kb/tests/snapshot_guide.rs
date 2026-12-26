//! The guide's page for a second writer of snapshots (#1616) is read here,
//! so it cannot drift: its records with the shared type, and its store in a
//! layout of its own with `cite make`.
mod checklist;
mod support;

use checklist::put;
use support::{TestResult, git, world};
use writfold_kb::Verb;
use writfold_kb::write::Write;
use writfold_kb::write::cite::CiteMake;
use writfold_sources::snapshot::{Snapshot, sha256_hex};

const PAGE: &str = include_str!("../../../docs/guide/snapshots.md");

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
fn the_record_on_the_page_is_read_and_taken() -> TestResult {
    let text = example("record")?;
    let record = Snapshot::parse(text.as_bytes()).ok_or("not a record")?;
    let body = b"hello world\n";
    assert_eq!(record.sha256, sha256_hex(body));
    assert_eq!(record.bytes, body.len() as u64);
    assert_eq!(record.taken_beside("body.html", support::NOW), Ok(()));
    // Every key of the example is one the shared type keeps.
    let written: serde_json::Value = serde_json::from_slice(&record.to_bytes())?;
    let shown: serde_json::Value = serde_json::from_str(&text)?;
    for (key, value) in shown.as_object().ok_or("an object")? {
        assert_eq!(written.get(key), Some(value), "{key}");
    }
    Ok(())
}

#[test]
fn every_record_example_is_one_of_the_two_tested() {
    assert_eq!(PAGE.matches("```json").count(), 2);
}

#[test]
fn cite_make_prints_the_pair_for_the_pages_own_layout() -> TestResult {
    let w = world(&[])?;
    let clone = w.base.join("own-store");
    std::fs::create_dir_all(&clone)?;
    git(&clone, &["init", "-q", "-b", "main"])?;
    git(&clone, &["config", "user.email", "t@example.invalid"])?;
    git(&clone, &["config", "user.name", "t"])?;
    let file = example("foreign-file")?;
    let record = example("foreign-record")?.replace("@SHA256@", &sha256_hex(file.as_bytes()));
    let parsed = Snapshot::parse(record.as_bytes()).ok_or("not a record")?;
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
    let (text, code) = w.run(&w.request(Verb::Write(Write::CiteMake(make))))?;
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("kind=code repo=own-store"), "{text}");
    let source = "\u{27e6}cite kind=ticket url=ABC-12 seen=2026-11-09T09:14Z\u{27e7}";
    assert!(text.contains(source), "{text}");
    assert!(PAGE.contains(source), "the page shows the pair it prints");
    Ok(())
}
