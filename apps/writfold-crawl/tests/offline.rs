//! End to end on a fixed world: the binary, a config, a world file and a
//! store in a temporary directory. No network, no live site.
use std::path::{Path, PathBuf};
use std::process::Command;
use writfold_sources::snapshot::{Report, Snapshot};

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
    let out = Command::new(env!("CARGO_BIN_EXE_writfold-crawl"))
        .args(["run", "--config"])
        .arg(d.path("crawl.toml"))
        .arg("--store")
        .arg(d.path("store"))
        .arg("--out")
        .arg(d.path("out"))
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

fn report(d: &Dir) -> Result<Report, Box<dyn std::error::Error>> {
    Ok(Report::parse(&std::fs::read(d.path("out/report.json"))?)?)
}

fn records(store: &Path) -> Vec<Snapshot> {
    let mut found = Vec::new();
    let mut stack = vec![store.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.to_string_lossy().ends_with(".snapshot.json") {
                found.extend(std::fs::read(&p).ok().and_then(|b| Snapshot::parse(&b)));
            }
        }
    }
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
    let r = report(&d)?;
    assert_eq!(r.counts.get("kept"), Some(&2));
    let first = r.outcomes.first().ok_or("no outcome")?;
    let file = first.file.as_deref().ok_or("no file")?;
    assert!(
        file.starts_with("snapshots/2026-12-19-web-example-org-spec-v2-"),
        "{file}"
    );
    assert_eq!(
        std::fs::read(d.path(&format!("store/{file}")))?,
        b"<h1>v2</h1>\n"
    );
    assert_eq!(
        first.cite.as_deref(),
        Some(
            "\u{27e6}cite kind=web url=https://example.org/spec/v2 seen=2026-12-19T09:14Z\u{27e7}"
        )
    );
    let recs = records(&d.path("store"));
    assert_eq!(recs.len(), 2);
    let spec = recs
        .iter()
        .find(|s| s.locator.ends_with("/spec/v2"))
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
    // Twelve hours later, offline: both copies are inside their lifetimes.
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
    assert_eq!(r.counts.get("reused"), Some(&2));
    let first = r.outcomes.first().ok_or("no outcome")?;
    assert_eq!(first.seen.as_deref(), Some(T0));
    assert!(
        first
            .cite
            .as_deref()
            .is_some_and(|c| c.contains("seen=2026-12-19T09:14Z"))
    );
    assert_eq!(
        records(&d.path("store")).len(),
        before,
        "nothing was written"
    );
    Ok(())
}

#[test]
fn offline_with_an_expired_or_empty_store_is_not_examined() -> Test {
    let d = setup("offline", &world(T0, OK_LIMITS))?;
    let (code, _) = run(&d, &["--offline"])?;
    assert_eq!(code, 2);
    assert_eq!(report(&d)?.not_examined.len(), 2);
    assert_eq!(run(&d, &["--world", &world_arg(&d)])?.0, 0);
    // Two days on: the one-day seed has expired, the seven-day one has not.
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
    assert_eq!(r.counts.get("not_examined"), Some(&1));
    assert_eq!(r.counts.get("reused"), Some(&1));
    assert!(
        records(&d.path("store")).len() == 2,
        "an offline run fetches and writes nothing"
    );
    Ok(())
}

#[test]
fn an_expired_copy_is_fetched_again_into_a_new_snapshot() -> Test {
    let d = setup("refetch", &world(T0, OK_LIMITS))?;
    assert_eq!(run(&d, &["--world", &world_arg(&d)])?.0, 0);
    std::fs::write(
        d.path("world.json"),
        world("2026-12-21T09:14:00Z", OK_LIMITS),
    )?;
    assert_eq!(run(&d, &["--world", &world_arg(&d)])?.0, 0);
    assert_eq!(
        report(&d)?.counts.get("kept"),
        Some(&1),
        "only the expired seed was fetched"
    );
    assert_eq!(records(&d.path("store")).len(), 3);
    Ok(())
}

#[test]
fn unavailable_denied_and_gone_make_the_run_incomplete() -> Test {
    for (status, word) in [
        (503, "unavailable"),
        (429, "unavailable"),
        (403, "denied"),
        (404, "gone"),
        (410, "gone"),
    ] {
        let limits = format!("{{\"status\": {status}}}");
        let d = setup(&format!("status{status}"), &world(T0, &limits))?;
        let (code, err) = run(&d, &["--world", &world_arg(&d)])?;
        assert_eq!(code, 2, "{status} {err}");
        let r = report(&d)?;
        assert_eq!(r.counts.get(word), Some(&1), "{status}");
        assert_eq!(
            r.counts.get("kept"),
            Some(&1),
            "the other seed is still kept"
        );
    }
    Ok(())
}

#[test]
fn a_redirect_or_an_unknown_status_is_an_error() -> Test {
    let d = setup("redirect", &world(T0, "{\"status\": 301}"))?;
    assert_eq!(run(&d, &["--world", &world_arg(&d)])?.0, 3);
    assert_eq!(report(&d)?.counts.get("error"), Some(&1));
    Ok(())
}

#[test]
fn other_bytes_at_the_path_are_a_conflict_and_nothing_is_replaced() -> Test {
    let d = setup("conflict", &world(T0, OK_LIMITS))?;
    assert_eq!(run(&d, &["--world", &world_arg(&d)])?.0, 0);
    let rec = records(&d.path("store"));
    let spec = rec
        .iter()
        .find(|s| s.locator.ends_with("/spec/v2"))
        .ok_or("no record")?;
    let body = std::fs::read_dir(d.path("store/snapshots"))?
        .flatten()
        .map(|e| e.path().join(&spec.file))
        .find(|p| p.exists())
        .ok_or("no body")?;
    std::fs::write(&body, "tampered")?;
    // The same fetch again, on the same day, after the copy expired by a one-day lifetime.
    std::fs::write(
        d.path("world.json"),
        world("2026-12-19T09:14:00Z", OK_LIMITS),
    )?;
    std::fs::write(
        d.path("crawl.toml"),
        CONFIG.replace("default_ttl = \"1d\"", "default_ttl = \"0h\""),
    )?;
    let (code, _) = run(&d, &["--world", &world_arg(&d)])?;
    assert_eq!(code, 3);
    assert_eq!(std::fs::read(&body)?, b"tampered", "nothing was replaced");
    assert_eq!(report(&d)?.counts.get("error"), Some(&1));
    Ok(())
}

#[test]
fn a_304_reuses_only_a_copy_with_the_same_validator() -> Test {
    let d = setup("notmodified", &world(T0, OK_LIMITS))?;
    assert_eq!(run(&d, &["--world", &world_arg(&d)])?.0, 0);
    let w = world("2026-12-21T09:14:00Z", OK_LIMITS).replace(
        "{\"status\": 200, \"body\": \"<h1>v2</h1>\\n\"",
        "{\"status\": 304, \"body\": \"\"",
    );
    std::fs::write(d.path("world.json"), &w)?;
    let (code, err) = run(&d, &["--world", &world_arg(&d)])?;
    assert_eq!(code, 0, "{err}");
    assert_eq!(
        report(&d)?.counts.get("reused"),
        Some(&2),
        "etag a1 matches"
    );
    std::fs::write(d.path("world.json"), w.replace("\\\"a1\\\"", "\\\"b2\\\""))?;
    let (code, _) = run(&d, &["--world", &world_arg(&d)])?;
    assert_eq!(code, 3, "another validator is not a reuse");
    assert_eq!(report(&d)?.counts.get("error"), Some(&1));
    Ok(())
}

#[test]
fn a_bad_config_or_a_missing_adapter_exits_3_without_writing() -> Test {
    let d = setup("bad", &world(T0, OK_LIMITS))?;
    std::fs::write(
        d.path("crawl.toml"),
        CONFIG.replace("example.org/limits", "other.test/limits"),
    )?;
    let (code, err) = run(&d, &["--world", &world_arg(&d)])?;
    assert_eq!(
        (code, d.path("out").exists(), d.path("store").exists()),
        (3, false, false),
        "{err}"
    );
    std::fs::write(d.path("crawl.toml"), CONFIG)?;
    let (code, err) = run(&d, &[])?;
    assert_eq!(code, 3);
    assert!(err.contains("no network adapter"), "{err}");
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
