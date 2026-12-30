//! `--seeds FILE` and golden `writfold-crawl-report/2` tests (#1620).
mod own_home;
use std::path::PathBuf;
use writfold_sources::snapshot::Report;

type Test = Result<(), Box<dyn std::error::Error>>;

const GOLDEN_V2: &str =
    include_str!("../../../crates/writfold-sources/tests/data/crawl-report-v2.json");

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Result<Self, std::io::Error> {
        let p = std::env::temp_dir().join(format!("wfseeds-{}-{name}", std::process::id()));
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

#[test]
fn golden_report_v2_parses_in_crawler_tests() -> Test {
    let r = Report::parse(GOLDEN_V2.as_bytes())?;
    assert_eq!(r.outcomes.len(), 2);
    assert_eq!(r.left.len(), 1);
    assert_eq!(r.findings.len(), 1);
    Ok(())
}

#[test]
fn seeds_flag_reads_owed_list_and_refuses_mismatched_source() -> Test {
    let d = Dir::new("seeds")?;
    let cfg = "schema = \"writfold-crawl/1\"\nsource = \"web\"\ndefault_ttl = \"1d\"\nallow = [\"https://example.org\"]\n";
    let world = "{\"now\": \"2026-12-19T09:14:00Z\", \"responses\": {\
        \"https://example.org/spec/v2\": {\"status\": 200, \"body\": \"<h1>v2</h1>\\n\", \"media_type\": \"text/html\"},\
        \"https://example.org/limits\": {\"status\": 200, \"body\": \"ten\\n\", \"media_type\": \"text/plain\"}}}";
    std::fs::write(d.path("crawl.toml"), cfg)?;
    std::fs::write(d.path("world.json"), world)?;
    std::fs::write(
        d.path("crawl.owed"),
        "web https://example.org/spec/v2\nweb https://example.org/limits\n",
    )?;
    let run = |owed: &str| -> Result<i32, Box<dyn std::error::Error>> {
        let out = crate::own_home::command(env!("CARGO_BIN_EXE_writfold-crawl"))
            .args(["run", "--config"])
            .arg(d.path("crawl.toml"))
            .arg("--store")
            .arg(d.path("store"))
            .arg("--seeds")
            .arg(d.path(owed))
            .arg("--world")
            .arg(d.path("world.json"))
            .output()?;
        Ok(out.status.code().unwrap_or(-1))
    };
    assert_eq!(run("crawl.owed")?, 0);
    let mut files: Vec<PathBuf> = std::fs::read_dir(d.path("store/reports"))?
        .flatten()
        .map(|e| e.path())
        .collect();
    files.sort();
    let r = Report::parse(&std::fs::read(files.pop().ok_or("no report")?)?)?;
    assert_eq!(r.outcomes.iter().filter(|o| o.outcome == "kept").count(), 2);

    std::fs::write(d.path("bad.owed"), "ticket TCK-12\n")?;
    assert_eq!(run("bad.owed")?, 3);

    std::fs::write(d.path("empty.owed"), "")?;
    assert_eq!(run("empty.owed")?, 2);
    Ok(())
}
