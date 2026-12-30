//! `kb lint` of `.writfold/links.toml` (#31): the tracker vocabulary's
//! schema, its keys, the trailer keys and each form.
use super::{File, Kind};
use crate::defs::Problem;
use crate::gate::def::Origin;
use crate::history::links::{PATH, check};
use std::path::Path;
use writfold_sources::diag::{Report, Source};

/// The KB root's tracker vocabulary, when it exists.
pub fn file(kb: &Path) -> Option<File> {
    let path = kb.join(PATH);
    if !path.is_file() {
        return None;
    }
    let (text, report) = match crate::defs::read_text(&path, PATH) {
        Ok(text) => {
            let mut report: Report = check(&text, PATH).err().unwrap_or_default();
            if report.sources.is_empty() {
                report.sources.push(Source {
                    file: PATH.to_owned(),
                    text: text.clone(),
                });
            }
            (text, report)
        }
        Err(Problem { report, .. }) => (String::new(), report),
    };
    Some(File {
        kind: Kind::Links,
        origin: Origin::Kb,
        dir: kb.join(".writfold"),
        stem: "links".into(),
        shown: PATH.into(),
        text,
        report,
    })
}
