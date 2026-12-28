//! `kb lint` over the runs' cover rows (#239): a row that cites a file of
//! its run that is not in this clone is `error[ref.absent]`, so a clone
//! missing evidence is named before a gate reads owed for it. Files only:
//! it parses each row's JSON for its references' recorded paths and asks
//! whether each exists. A `runs/` (or a run's `covers/`) that cannot be
//! listed is `file.unlisted`, never silence.
use crate::defs::Sink;
use std::path::Path;
use writfold_core::diag::{Report, Severity};

/// The names in `dir`, sorted; `Err` with why when it cannot be listed.
fn names(dir: &Path) -> Result<Vec<String>, String> {
    let read = std::fs::read_dir(dir).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for entry in read {
        let entry = entry.map_err(|e| e.to_string())?;
        out.push(entry.file_name().to_string_lossy().into_owned());
    }
    out.sort();
    Ok(out)
}

fn unlisted(report: &mut Report, shown: &str, why: &str) {
    let mut sink = Sink::new(shown, "");
    sink.push(
        Severity::Error,
        "file.unlisted",
        None,
        format!("{shown} could not be listed ({why}); a cover row in it may cite a file that is not here"),
    );
    report.extend(sink.report());
}

/// Every cited path of one cover row that is not here.
fn absent(kb: &Path, text: &str) -> Vec<String> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };
    (value["evidence"].as_array().into_iter().flatten())
        .filter_map(|e| e["path"].as_str())
        .filter(|p| p.starts_with("runs/") && crate::gate::places::contained(p))
        .filter(|p| !kb.join(p).exists())
        .map(str::to_owned)
        .collect()
}

/// Every cover row of every run that cites a file not here.
pub fn check(kb: &Path) -> Report {
    let mut report = Report::default();
    let runs = kb.join("runs");
    if !runs.exists() {
        return report;
    }
    let dirs = match names(&runs) {
        Ok(dirs) => dirs,
        Err(why) => {
            unlisted(&mut report, "runs", &why);
            return report;
        }
    };
    for run in dirs {
        let covers = runs.join(&run).join("covers");
        if !covers.is_dir() {
            continue;
        }
        let shown_dir = format!("runs/{run}/covers");
        let files = match names(&covers) {
            Ok(files) => files,
            Err(why) => {
                unlisted(&mut report, &shown_dir, &why);
                continue;
            }
        };
        for name in files.iter().filter(|n| n.ends_with(".json")) {
            let shown = format!("{shown_dir}/{name}");
            let text = crate::files::text(covers.join(name)).unwrap_or_default();
            for path in absent(kb, &text) {
                let mut sink = Sink::new(&shown, &text);
                let d = sink.push(
                    Severity::Error,
                    "ref.absent",
                    None,
                    format!("cover row {shown} cites {path}, which is not in this clone"),
                );
                d.help = Some(format!(
                    "commit {path} where the row was written, or cover the item again"
                ));
                report.extend(sink.report());
            }
        }
    }
    report
}
