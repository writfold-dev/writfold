//! A look and a cite over a copy that has a crawler's record beside it,
//! and a record that is not taken.
use super::*;

/// A fetched copy and its record, committed in the store the way
/// `writfold-crawl` leaves them.
fn fetched(clone: &Path) -> TestResult<PathBuf> {
    use writfold_sources::snapshot::{Fetch, Snapshot, sha256_hex};
    let body = b"<h1>v2</h1>\n";
    let dir = clone.join("snapshots/2026-11-09-page-example-org-spec-v2-ab12cd34");
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("body.html"), body)?;
    let mut record = Snapshot::new(
        "body.html",
        &sha256_hex(body),
        body.len() as u64,
        "page",
        "https://example.org/spec/v2",
        "2026-11-09T09:14:00Z",
    );
    record.by = Some("writfold-crawl 0.6.0".into());
    record.fetch = Some(Fetch {
        media_type: Some("text/html".into()),
        ..Fetch::default()
    });
    std::fs::write(dir.join("body.html.snapshot.json"), record.to_bytes())?;
    git(clone, &["add", "-A"])?;
    git(clone, &["commit", "-q", "-m", "fetched"])?;
    git(clone, &["push", "-q", "origin", "HEAD"])?;
    Ok(dir.join("body.html"))
}

fn from_record(w: &World, file: &Path, locator: &str) -> writfold_kb::error::Result<String> {
    let o = Observe {
        locator: locator.into(),
        item: Some("review.perf".into()),
        run: Some(RUN.into()),
        snapshot: Some(file.display().to_string()),
        ..Observe::default()
    };
    Ok(writfold_kb::run(&w.request(Verb::Write(Write::Observe(o))))?.text)
}

#[test]
fn a_crawlers_record_supplies_the_source_locator_and_time() -> TestResult {
    let (w, clone) = stored("")?;
    let file = fetched(&clone)?;
    let why = refusal(from_record(&w, &file, "https://other.test/x"));
    assert!(why.contains("is not the record's"), "{why}");
    assert_eq!(observed(&w), 0);
    let text = from_record(&w, &file, "")?;
    assert!(text.contains("recorded runs/"), "{text}");
    let path = text
        .lines()
        .find_map(|l| l.split("recorded ").nth(1))
        .and_then(|r| r.split(' ').next())
        .ok_or("no path")?;
    let saved = std::fs::read_to_string(w.kb.join(path))?;
    assert!(saved.contains("\"source\": \"page\""), "{saved}");
    assert!(
        saved.contains("\"locator\": \"https://example.org/spec/v2\""),
        "{saved}"
    );
    assert!(
        saved.contains("\"observed\": \"2026-11-09T09:14:00Z\""),
        "{saved}"
    );
    assert!(
        saved.contains("kind=page url=https://example.org/spec/v2 seen=2026-11-09T09:14Z"),
        "the time it was fetched, not now: {saved}"
    );
    assert!(
        saved.contains("\"snapshot\": \"⟦cite kind=code repo=scratch rev="),
        "{saved}"
    );
    Ok(())
}

#[test]
fn a_file_without_a_record_still_needs_its_flags() -> TestResult {
    let (w, clone) = stored("")?;
    let file = fetched(&clone)?;
    std::fs::write(clone.join("plain.html"), "x\n")?;
    let why = refusal(from_record(&w, &clone.join("plain.html"), ""));
    assert!(why.contains("observe needs --source"), "{why}");
    let _ = file;
    Ok(())
}

#[test]
fn cite_make_prints_the_pair_for_a_copy_with_a_record() -> TestResult {
    use writfold_kb::write::cite::CiteMake;
    let (w, clone) = stored("")?;
    let file = fetched(&clone)?;
    let rel = file.strip_prefix(&clone)?.display().to_string();
    let make = |path: &str| {
        w.run(&w.request(Verb::Write(Write::CiteMake(CiteMake {
            repo: "scratch".into(),
            path: path.to_owned(),
            first: 1,
            last: 1,
            ..CiteMake::default()
        }))))
    };
    let (text, code) = make(&rel)?;
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("kind=code repo=scratch"), "{text}");
    assert!(
        text.contains(
            "\u{27e6}cite kind=page url=https://example.org/spec/v2 seen=2026-11-09T09:14Z\u{27e7}"
        ),
        "{text}"
    );
    let (text, code) = make("README.md")?;
    assert_eq!(code, 0, "{text}");
    assert!(
        !text.contains("kind=page"),
        "no record, no source token: {text}"
    );
    Ok(())
}

/// The record beside [`fetched`]'s copy with one string of it changed, and
/// committed.
fn altered(clone: &Path, key: &str, value: &str) -> TestResult<PathBuf> {
    let file = fetched(clone)?;
    let prov = PathBuf::from(format!("{}.snapshot.json", file.display()));
    let mut record: serde_json::Value = serde_json::from_slice(&std::fs::read(&prov)?)?;
    record[key] = value.into();
    std::fs::write(&prov, serde_json::to_vec_pretty(&record)?)?;
    git(clone, &["commit", "-q", "-am", "altered"])?;
    git(clone, &["push", "-q", "origin", "HEAD"])?;
    Ok(file)
}

#[test]
fn a_record_about_another_file_or_from_later_is_not_taken() -> TestResult {
    use writfold_kb::write::cite::CiteMake;
    for (key, value, said) in [
        ("file", "../body.html", "not the name of the file"),
        (
            "taken",
            "2099-01-01T00:00:00Z",
            "after this machine's clock",
        ),
    ] {
        let (w, clone) = stored("")?;
        let file = altered(&clone, key, value)?;
        let why = refusal(from_record(&w, &file, ""));
        assert!(why.contains("observe needs --source"), "{why}");
        assert!(why.contains(said), "{why}");
        assert_eq!(observed(&w), 0);
        let rel = file.strip_prefix(&clone)?.display().to_string();
        let (text, code) = w.run(&w.request(Verb::Write(Write::CiteMake(CiteMake {
            repo: "scratch".into(),
            path: rel,
            first: 1,
            last: 1,
            ..CiteMake::default()
        }))))?;
        assert_eq!(code, 0, "{text}");
        assert!(!text.contains("kind=page"), "{text}");
        assert!(text.contains(said), "{text}");
    }
    Ok(())
}

#[test]
fn a_linked_record_is_not_taken() -> TestResult {
    let (w, clone) = stored("")?;
    let file = fetched(&clone)?;
    let prov = PathBuf::from(format!("{}.snapshot.json", file.display()));
    let away = w.base.join("away.json");
    std::fs::rename(&prov, &away)?;
    std::os::unix::fs::symlink(&away, &prov)?;
    let why = refusal(from_record(&w, &file, ""));
    assert!(why.contains("a symbolic link"), "{why}");
    Ok(())
}
