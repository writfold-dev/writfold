//! End to end on a fixed world: the binary, a config, a world file and a
//! store in a temporary directory. No network, no live site.
mod own_home;
use std::path::{Path, PathBuf};
use writfold_sources::snapshot::{Report, Snapshot, parse_report_name};

type Test = Result<(), Box<dyn std::error::Error>>;

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Result<Self, std::io::Error> {
        let p = std::env::temp_dir().join(format!("wfcrawl-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p)?;
        Ok(Self(p))
    }
    fn path(&self, rel: &str) -> PathBuf {
        self.0.join(rel)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const CONFIG: &str = "schema = \"writfold-crawl/1\"\nsource = \"web\"\ndefault_ttl = \"1d\"\nallow = [\"https://example.org\"]\n\n[seed.a]\nurl = \"https://example.org/spec/v2\"\n\n[seed.b]\nurl = \"https://example.org/limits\"\nttl = \"7d\"\n";
const T0: &str = "2026-12-19T09:14:00Z";

fn world(now: &str, limits: &str) -> String {
    format!(
        "{{\"now\": \"{now}\", \"responses\": {{\
         \"https://example.org/spec/v2\": {{\"status\": 200, \"body\": \"<h1>v2</h1>\\n\", \"media_type\": \"text/html\", \"etag\": \"\\\"a1\\\"\"}},\
         \"https://example.org/limits\": {limits}}}}}"
    )
}

const OK_LIMITS: &str =
    "{\"status\": 200, \"body\": \"ten per day\\n\", \"media_type\": \"text/plain\"}";

fn run(d: &Dir, args: &[&str]) -> Result<(i32, String), Box<dyn std::error::Error>> {
    let out = crate::own_home::command(env!("CARGO_BIN_EXE_writfold-crawl"))
        .args(["run", "--config"])
        .arg(d.path("crawl.toml"))
        .arg("--store")
        .arg(d.path("store"))
        .args(args)
        .output()?;
    let text = String::from_utf8_lossy(&out.stderr).into_owned();
    Ok((out.status.code().unwrap_or(-1), text))
}

fn setup(name: &str, world_json: &str) -> Result<Dir, std::io::Error> {
    let d = Dir::new(name)?;
    std::fs::write(d.path("crawl.toml"), CONFIG)?;
    std::fs::write(d.path("world.json"), world_json)?;
    Ok(d)
}

fn newest_report(d: &Dir) -> Result<(String, Report), Box<dyn std::error::Error>> {
    let mut names: Vec<PathBuf> = std::fs::read_dir(d.path("store/reports"))?
        .flatten()
        .map(|e| e.path())
        .collect();
    names.sort();
    let last = names.pop().ok_or("no report in store/reports")?;
    let name = last
        .file_name()
        .ok_or("no filename")?
        .to_string_lossy()
        .into_owned();
    let parsed = Report::parse(&std::fs::read(&last)?)?;
    Ok((name, parsed))
}

fn report(d: &Dir) -> Result<Report, Box<dyn std::error::Error>> {
    Ok(newest_report(d)?.1)
}

fn count_outcome(r: &Report, word: &str) -> usize {
    r.outcomes.iter().filter(|o| o.outcome == word).count()
}

fn records(store: &Path) -> Vec<(String, Snapshot)> {
    let mut found = Vec::new();
    let mut stack = vec![store.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.to_string_lossy().ends_with(".snapshot.json") {
                let name = p
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if let Some(rec) = std::fs::read(&p).ok().and_then(|b| Snapshot::parse(&b)) {
                    found.push((name, rec));
                }
            }
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

fn world_arg(d: &Dir) -> String {
    d.path("world.json").to_string_lossy().into_owned()
}

#[test]
fn a_fixed_world_is_fetched_kept_and_reported() -> Test {
    let d = setup("kept", &world(T0, OK_LIMITS))?;
    let (code, err) = run(&d, &["--world", &world_arg(&d)])?;
    assert_eq!(code, 0, "{err}");
    let (name, r) = newest_report(&d)?;
    assert_eq!(
        parse_report_name(&name),
        writfold_sources::instant::parse(T0)
    );
    assert_eq!(r.claimed, "whole");
    assert_eq!(r.stop, "done");
    assert_eq!(count_outcome(&r, "kept"), 2);
    assert!(r.left.is_empty());
    let first = r.outcomes.first().ok_or("no outcome")?;
    assert_eq!(first.source, "web");
    let file = first.file.as_deref().ok_or("no file")?;
    assert!(
        file.starts_with("snapshots/2026-12-19-web-example-org-spec-v2-"),
        "{file}"
    );
    assert_eq!(
        std::fs::read(d.path(&format!("store/{file}")))?,
        b"<h1>v2</h1>\n"
    );
    assert_eq!(first.seen.as_deref(), Some(T0));
    let recs = records(&d.path("store"));
    assert_eq!(recs.len(), 2);
    let (_, spec) = recs
        .iter()
        .find(|(_, s)| s.locator.ends_with("/spec/v2"))
        .ok_or("no record")?;
    assert_eq!(
        spec.by.as_deref().map(|b| b.starts_with("writfold-crawl ")),
        Some(true)
    );
    assert_eq!(
        spec.fetch.as_ref().and_then(|f| f.etag.as_deref()),
        Some("\"a1\"")
    );
    assert_eq!(spec.taken, T0);
    Ok(())
}

#[test]
fn a_reused_copy_reports_the_time_it_was_fetched() -> Test {
    let d = setup("reuse", &world(T0, OK_LIMITS))?;
    assert_eq!(run(&d, &["--world", &world_arg(&d)])?.0, 0);
    std::fs::write(d.path("later.json"), "{\"now\": \"2026-12-19T21:14:00Z\"}")?;
    let before = records(&d.path("store")).len();
    let (code, err) = run(
        &d,
        &[
            "--offline",
            "--world",
            &d.path("later.json").to_string_lossy(),
        ],
    )?;
    assert_eq!(code, 0, "{err}");
    let r = report(&d)?;
    assert_eq!(count_outcome(&r, "reused"), 2);
    let first = r.outcomes.first().ok_or("no outcome")?;
    assert_eq!(first.seen.as_deref(), Some(T0));
    assert_eq!(
        records(&d.path("store")).len(),
        before,
        "nothing was written"
    );
    Ok(())
}

#[test]
fn offline_with_an_expired_or_empty_store_goes_to_left() -> Test {
    let d = setup("offline", &world(T0, OK_LIMITS))?;
    std::fs::write(d.path("t0.json"), format!("{{\"now\": \"{T0}\"}}"))?;
    let (code, _) = run(
        &d,
        &["--offline", "--world", &d.path("t0.json").to_string_lossy()],
    )?;
    assert_eq!(code, 2);
    let r = report(&d)?;
    assert_eq!(r.left.len(), 2);
    assert!(r.outcomes.is_empty());
    assert_eq!(r.claimed, "incomplete");

    std::fs::write(
        d.path("world.json"),
        world("2026-12-19T09:15:00Z", OK_LIMITS),
    )?;
    assert_eq!(run(&d, &["--world", &world_arg(&d)])?.0, 0);
    std::fs::write(d.path("later.json"), "{\"now\": \"2026-12-21T09:14:00Z\"}")?;
    let (code, _) = run(
        &d,
        &[
            "--offline",
            "--world",
            &d.path("later.json").to_string_lossy(),
        ],
    )?;
    assert_eq!(code, 2);
    let r = report(&d)?;
    assert_eq!(r.left.len(), 1);
    assert_eq!(count_outcome(&r, "reused"), 1);
    assert!(
        records(&d.path("store")).len() == 2,
        "an offline run fetches and writes nothing"
    );
    Ok(())
}

#[test]
fn confirmations_probe_records_same_bytes_and_not_modified_and_reuses_within_ttl() -> Test {
    let d = Dir::new("probe")?;
    let cfg = "schema = \"writfold-crawl/1\"\nsource = \"web\"\ndefault_ttl = \"1h\"\nallow = [\"https://example.org\"]\n\n[seed.a]\nurl = \"https://example.org/a\"\n";
    std::fs::write(d.path("crawl.toml"), cfg)?;
    let step = |now: &str, status: u16| -> Result<Report, Box<dyn std::error::Error>> {
        let w = format!(
            "{{\"now\": \"{now}\", \"responses\": {{\"https://example.org/a\": {{\"status\": {status}, \"body\": \"same bytes\\n\", \"media_type\": \"text/plain\", \"etag\": \"\\\"e1\\\"\"}}}}}}"
        );
        std::fs::write(d.path("world.json"), w)?;
        let (code, err) = run(&d, &["--world", &world_arg(&d)])?;
        assert_eq!(code, 0, "{now}: {err}");
        report(&d)
    };

    // 09:00 -> initial fetch: kept
    let r1 = step("2026-12-26T09:00:00Z", 200)?;
    assert_eq!(r1.outcomes[0].outcome, "kept");
    assert_eq!(r1.outcomes[0].seen.as_deref(), Some("2026-12-26T09:00:00Z"));
    let first_rel = r1.outcomes[0].file.clone().ok_or("no file")?;
    let first_record_path = d.path(&format!("store/{first_rel}.snapshot.json"));
    let first_record_before = std::fs::read(&first_record_path)?;

    // 15:00 -> expired, 200 with same bytes -> confirmed (same-bytes)
    let r2 = step("2026-12-26T15:00:00Z", 200)?;
    assert_eq!(r2.outcomes[0].outcome, "confirmed");
    assert_eq!(r2.outcomes[0].seen.as_deref(), Some("2026-12-26T15:00:00Z"));
    assert_eq!(r2.outcomes[0].file.as_deref(), Some(first_rel.as_str()));

    // 15:30 -> inside 1h lifetime from 15:00 confirmation -> reused without asking!
    std::fs::write(d.path("world.json"), "{\"now\": \"2026-12-26T15:30:00Z\"}")?;
    let (code, err) = run(&d, &["--offline", "--world", &world_arg(&d)])?;
    assert_eq!(code, 0, "{err}");
    let r3 = report(&d)?;
    assert_eq!(r3.outcomes[0].outcome, "reused");
    assert_eq!(r3.outcomes[0].seen.as_deref(), Some("2026-12-26T15:00:00Z"));

    // 16:01 -> expired again, 304 matching etag -> confirmed (not-modified)
    let r4 = step("2026-12-26T16:01:00Z", 304)?;
    assert_eq!(r4.outcomes[0].outcome, "confirmed");
    assert_eq!(r4.outcomes[0].seen.as_deref(), Some("2026-12-26T16:01:00Z"));

    // First record untouched; two confirmation records written beside it.
    assert_eq!(std::fs::read(&first_record_path)?, first_record_before);
    let recs = records(&d.path("store"));
    assert_eq!(recs.len(), 3, "1 first + 2 confirmation records");
    let c1 = recs
        .iter()
        .find(|(n, _)| n == "body.txt.20261226T150000Z.snapshot.json")
        .ok_or("missing same-bytes confirmation")?;
    assert_eq!(
        c1.1.fetch.as_ref().and_then(|f| f.confirmed.as_deref()),
        Some("same-bytes")
    );
    assert_eq!(
        c1.1.fetch.as_ref().and_then(|f| f.etag.as_deref()),
        Some("\"e1\"")
    );
    let c2 = recs
        .iter()
        .find(|(n, _)| n == "body.txt.20261226T160100Z.snapshot.json")
        .ok_or("missing not-modified confirmation")?;
    assert_eq!(
        c2.1.fetch.as_ref().and_then(|f| f.confirmed.as_deref()),
        Some("not-modified")
    );
    assert_eq!(
        c2.1.fetch.as_ref().and_then(|f| f.etag.as_deref()),
        Some("\"e1\"")
    );
    Ok(())
}

#[test]
fn an_expired_copy_with_changed_bytes_is_kept_in_a_new_snapshot() -> Test {
    let d = setup("refetch", &world(T0, OK_LIMITS))?;
    assert_eq!(run(&d, &["--world", &world_arg(&d)])?.0, 0);
    let updated = world("2026-12-21T09:14:00Z", OK_LIMITS).replace("<h1>v2</h1>", "<h1>v3</h1>");
    std::fs::write(d.path("world.json"), updated)?;
    assert_eq!(run(&d, &["--world", &world_arg(&d)])?.0, 0);
    let r = report(&d)?;
    assert_eq!(count_outcome(&r, "kept"), 1);
    assert_eq!(count_outcome(&r, "reused"), 1);
    assert_eq!(records(&d.path("store")).len(), 3);
    Ok(())
}

#[test]
fn unavailable_denied_exit_2_and_gone_exits_1() -> Test {
    for (status, word, want_code) in [
        (503, "unavailable", 2),
        (429, "unavailable", 2),
        (403, "denied", 2),
        (404, "gone", 1),
        (410, "gone", 1),
    ] {
        let limits = format!("{{\"status\": {status}}}");
        let d = setup(&format!("status{status}"), &world(T0, &limits))?;
        let (code, err) = run(&d, &["--world", &world_arg(&d)])?;
        assert_eq!(code, want_code, "{status} {err}");
        let r = report(&d)?;
        assert_eq!(count_outcome(&r, word), 1, "{status}");
        assert_eq!(count_outcome(&r, "kept"), 1, "the other seed is still kept");
    }
    Ok(())
}

#[test]
fn a_redirect_or_an_unknown_status_is_an_error() -> Test {
    let d = setup("redirect", &world(T0, "{\"status\": 301}"))?;
    assert_eq!(run(&d, &["--world", &world_arg(&d)])?.0, 3);
    assert_eq!(count_outcome(&report(&d)?, "error"), 1);
    Ok(())
}

#[test]
fn other_bytes_at_the_path_are_a_conflict_and_nothing_is_replaced() -> Test {
    let d = setup("conflict", &world(T0, OK_LIMITS))?;
    assert_eq!(run(&d, &["--world", &world_arg(&d)])?.0, 0);
    let rec = records(&d.path("store"));
    let (_, spec) = rec
        .iter()
        .find(|(_, s)| s.locator.ends_with("/spec/v2"))
        .ok_or("no record")?;
    let body = std::fs::read_dir(d.path("store/snapshots"))?
        .flatten()
        .map(|e| e.path().join(&spec.file))
        .find(|p| p.exists())
        .ok_or("no body")?;
    std::fs::write(&body, "tampered")?;
    std::fs::write(
        d.path("world.json"),
        world("2026-12-19T09:15:00Z", OK_LIMITS),
    )?;
    std::fs::write(
        d.path("crawl.toml"),
        CONFIG.replace("default_ttl = \"1d\"", "default_ttl = \"0h\""),
    )?;
    let (code, _) = run(&d, &["--world", &world_arg(&d)])?;
    assert_eq!(code, 3);
    assert_eq!(std::fs::read(&body)?, b"tampered", "nothing was replaced");
    assert_eq!(count_outcome(&report(&d)?, "error"), 1);
    Ok(())
}

#[test]
fn a_304_confirms_only_a_copy_with_the_same_validator() -> Test {
    let d = setup("notmodified", &world(T0, OK_LIMITS))?;
    assert_eq!(run(&d, &["--world", &world_arg(&d)])?.0, 0);
    let w = world("2026-12-21T09:14:00Z", OK_LIMITS).replace(
        "{\"status\": 200, \"body\": \"<h1>v2</h1>\\n\"",
        "{\"status\": 304, \"body\": \"\"",
    );
    std::fs::write(d.path("world.json"), &w)?;
    let (code, err) = run(&d, &["--world", &world_arg(&d)])?;
    assert_eq!(code, 0, "{err}");
    let r = report(&d)?;
    assert_eq!(count_outcome(&r, "confirmed"), 1, "etag a1 confirms spec");
    assert_eq!(count_outcome(&r, "reused"), 1, "limits still fresh");
    assert_eq!(
        r.outcomes[0].seen.as_deref(),
        Some("2026-12-21T09:14:00Z"),
        "304 confirmation updates seen"
    );
    std::fs::write(
        d.path("world.json"),
        w.replace("2026-12-21T09:14:00Z", "2026-12-23T09:14:00Z")
            .replace("\\\"a1\\\"", "\\\"b2\\\""),
    )?;
    let (code, _) = run(&d, &["--world", &world_arg(&d)])?;
    assert_eq!(code, 3, "another validator is not a confirmation");
    assert_eq!(count_outcome(&report(&d)?, "error"), 1);
    Ok(())
}

#[test]
fn a_bad_config_exits_3_without_writing() -> Test {
    let d = setup("bad", &world(T0, OK_LIMITS))?;
    std::fs::write(
        d.path("crawl.toml"),
        CONFIG.replace("example.org/limits", "other.test/limits"),
    )?;
    let (code, err) = run(&d, &["--world", &world_arg(&d)])?;
    assert_eq!((code, d.path("store").exists()), (3, false), "{err}");
    Ok(())
}

#[test]
fn credentials_are_never_echoed() -> Test {
    let d = setup("secret", &world(T0, OK_LIMITS))?;
    std::fs::write(
        d.path("crawl.toml"),
        CONFIG.replace(
            "https://example.org/limits",
            "https://me:hunter2@example.org/limits",
        ),
    )?;
    let (code, err) = run(&d, &["--world", &world_arg(&d)])?;
    assert_eq!(code, 3);
    assert!(!err.contains("hunter2"), "{err}");
    Ok(())
}
