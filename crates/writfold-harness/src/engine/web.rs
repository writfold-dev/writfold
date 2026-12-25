//! The web call's refusals that are no file's plain `off` (#677, #1339), and
//! the lines that list an origin. Everything else about a `web` call is
//! `permit`'s word: held when the operator lists the origin, asked about when
//! nobody spoke of it.
use super::Engine;
use crate::site::Verdict;
use crate::standings::{OWN_FILE, PROJECT_FILE};
use crate::tool::{Call, Kind};
use crate::web::{is_local, origin_of};

impl Engine {
    pub(super) fn web_refusal(&self, call: &Call) -> Option<Verdict> {
        let Some(origin) = origin_of(&call.subject) else {
            return Some(Verdict::deny(
                "the web tool takes one absolute http or https URL with no credentials",
                "name the page as https://host/path",
            ));
        };
        if (self.standings.web_project.as_deref()).is_some_and(|list| !list.contains(&origin)) {
            return Some(Verdict::deny(
                &format!(
                    "{PROJECT_FILE} lists the origins of this project, and {origin} is not one"
                ),
                &format!(
                    "add \"{origin}\" to `allow` under `[web]` in {PROJECT_FILE}, or take that list out"
                ),
            ));
        }
        None
    }

    /// What the box of a web call says of where the request goes.
    pub(super) fn web_rows(&self, call: &Call) -> Vec<String> {
        let origin = (call.kind == Kind::Web).then(|| origin_of(&call.subject));
        let listed = |origin: &String| self.standings.web_operator.contains(origin);
        let Some(origin) = origin.flatten().filter(|origin| !listed(origin)) else {
            return Vec::new();
        };
        let near = match is_local(&origin) {
            true => ", an address of this machine or of a private network,",
            false => "",
        };
        vec![format!("{origin}{near} is not on your list of web origins")]
    }

    /// The lines that put `origin` on the operator's list, as they can be
    /// written into the file.
    pub(super) fn lists(&self, origin: &str) -> String {
        match self.standings.web_operator.is_empty() {
            true => {
                let new = "a new file starts with `schema = \"writfold-harness/1\"`";
                format!(
                    "write the two lines `[web]` and `allow = [\"{origin}\"]` in {OWN_FILE} ({new})"
                )
            }
            false => format!("add \"{origin}\" to `allow` under `[web]` in {OWN_FILE}"),
        }
    }
}
