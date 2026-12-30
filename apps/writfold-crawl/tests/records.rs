//! Which records of a store a run takes (#1625): one about the file it
//! stands beside, and not dated after the clock.
mod own_home;
use std::path::{Path, PathBuf};
use writfold_sources::snapshot::{Report, Snapshot, sha256_hex};

type Test = Result<(), Box<dyn std::error::Error>>;

const URL: &str = "https://example.org/page";
const CONFIG: &str = "schema = \"writfold-crawl/1\"\nsource = \"web\"\ndefault_ttl = \"1d\"\nallow = [\"https://example.org\"]\n\n[seed.a]\nurl = \"https://example.org/page\"\n";
const NOW: &str = "2026-12-19T12:00:00Z";
const BODY: &[u8] = b"ten per day\n";

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Result<Self, std::io::Error> {
        let p = std::env::temp_dir().join(format!("wfrecords-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(p.join("store/snapshots/kept"))?;
        std::fs::write(p.join("crawl.toml"), CONFIG)?;
        std::fs::write(p.join("world.json"), format!("{{\"now\": \"{NOW}\"}}"))?;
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

/// A record of `BODY` naming `file`, taken at `taken`, written at `at`.
fn record(at: &Path, file: &str, taken: &str) -> std::io::Result<()> {
    let sha = sha256_hex(BODY);
    let record = Snapshot::new(file, &sha, BODY.len() as u64, "web", URL, taken);
    std::fs::write(at, record.to_bytes())
}

/// An offline run: what the report says of the one seed.
fn offline(d: &Dir) -> Result<(String, Option<String>), Box<dyn std::error::Error>> {
    crate::own_home::command(env!("CARGO_BIN_EXE_writfold-crawl"))
        .args(["run", "--offline", "--config"])
        .arg(d.path("crawl.toml"))
        .arg("--store")
        .arg(d.path("store"))
        .arg("--world")
        .arg(d.path("world.json"))
        .output()?;
    let mut files: Vec<PathBuf> = std::fs::read_dir(d.path("store/reports"))?
        .flatten()
        .map(|e| e.path())
        .collect();
    files.sort();
    let last = files.pop().ok_or("no report in store/reports")?;
    let report = Report::parse(&std::fs::read(last)?)?;
    if let Some(o) = report.outcomes.first() {
        Ok((o.outcome.clone(), o.reason.clone()))
    } else if let Some(l) = report.left.first() {
        Ok(("not_examined".to_owned(), l.reason.clone()))
    } else {
        Ok(("not_examined".to_owned(), None))
    }
}

#[test]
fn a_record_is_taken_only_about_the_file_beside_it() -> Test {
    let d = Dir::new("beside")?;
    let dir = d.path("store/snapshots/kept");
    std::fs::write(dir.join("body.txt"), BODY)?;
    record(&dir.join("body.txt.snapshot.json"), "body.txt", NOW)?;
    assert_eq!(offline(&d)?.0, "reused", "a record beside its file is read");
    std::fs::write(d.path("store/elsewhere.txt"), BODY)?;
    for file in ["../../elsewhere.txt", "./body.txt", "other.txt"] {
        std::fs::write(dir.join("other.txt"), BODY)?;
        record(&dir.join("body.txt.snapshot.json"), file, NOW)?;
        assert_ne!(offline(&d)?.0, "reused", "{file}");
    }
    Ok(())
}

#[test]
fn no_symbolic_link_is_on_the_way_to_a_record_or_its_file() -> Test {
    use std::os::unix::fs::symlink;
    for linked in ["body", "record", "folder", "snapshots"] {
        let d = Dir::new(linked)?;
        let dir = d.path("store/snapshots/kept");
        std::fs::write(dir.join("body.txt"), BODY)?;
        record(&dir.join("body.txt.snapshot.json"), "body.txt", NOW)?;
        let from = match linked {
            "body" => dir.join("body.txt"),
            "record" => dir.join("body.txt.snapshot.json"),
            "folder" => dir.clone(),
            _ => d.path("store/snapshots"),
        };
        let to = d.path("moved");
        std::fs::rename(&from, &to)?;
        symlink(&to, &from)?;
        assert_ne!(offline(&d)?.0, "reused", "{linked}");
    }
    Ok(())
}

#[test]
fn a_record_from_after_the_clock_is_not_taken_and_the_report_says_so() -> Test {
    for (name, taken, taken_is_read) in [
        ("now", NOW, true),
        ("a-second-later", "2026-12-19T12:00:01Z", false),
        ("far", "2099-01-01T00:00:00Z", false),
    ] {
        let d = Dir::new(name)?;
        let dir = d.path("store/snapshots/kept");
        std::fs::write(dir.join("body.txt"), BODY)?;
        record(&dir.join("body.txt.snapshot.json"), "body.txt", taken)?;
        let (outcome, reason) = offline(&d)?;
        assert_eq!(outcome == "reused", taken_is_read, "{name}: {outcome}");
        let said = reason.is_some_and(|r| r.contains("after this machine's clock"));
        assert_eq!(said, !taken_is_read, "{name}");
    }
    Ok(())
}
