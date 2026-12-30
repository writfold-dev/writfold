//! `snapshots check --store NAME [--rev REV] (--report PATH | --report-newest FOLDER)
//! --owed FILE [--in FOLDER] [--allow-withheld] [--out FILE]`: parsing only;
//! `writfold-kb` reads the committed store and judges the hand-in (#1621).
use super::args::Common;
use super::writes::{get, need, switch};
use std::path::Path;
use writfold_kb::Verb;
use writfold_kb::store::snapshots_check::{Check, ReportPick, SnapshotsVerb};

/// The flags `snapshots` accepts.
pub const FLAGS: &[&str] = &[
    "store",
    "rev",
    "report",
    "report-newest",
    "owed",
    "in",
    "out",
    "allow-withheld",
];

pub fn verb(common: &Common, positional: &[String], cwd: &Path) -> Result<Verb, String> {
    let [sub] = positional else {
        return Err(
            "usage: snapshots check --store NAME [--rev REV] (--report PATH | --report-newest FOLDER) --owed FILE [--in FOLDER] [--allow-withheld] [--out FILE]".into(),
        );
    };
    if sub != "check" {
        return Err(format!("unknown snapshots subcommand {sub}"));
    }
    let store = need(common, "snapshots check", "store")?;
    let owed = cwd.join(need(common, "snapshots check", "owed")?);
    let report = match (get(common, "report"), get(common, "report-newest")) {
        (Some(path), None) => ReportPick::Path(path),
        (None, Some(folder)) => ReportPick::Newest(folder),
        (Some(_), Some(_)) => {
            return Err("snapshots check takes --report or --report-newest, not both".into());
        }
        (None, None) => {
            return Err("snapshots check needs --report PATH or --report-newest FOLDER".into());
        }
    };
    let out = get(common, "out").map(|p| cwd.join(p));
    Ok(Verb::Snapshots(SnapshotsVerb::Check(Box::new(Check {
        store,
        rev: get(common, "rev"),
        report,
        owed,
        in_dir: get(common, "in"),
        allow_withheld: switch(common, "allow-withheld"),
        out,
    }))))
}
