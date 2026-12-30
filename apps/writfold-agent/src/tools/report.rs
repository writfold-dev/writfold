//! `report`: a draft about a fault of Writfold itself (#889). The model names
//! the tool and says what it expected and got; the text is redacted and kept
//! on this machine by `writfold-kb`, as `kb report draft` keeps it. Nothing
//! here opens a connection or writes in the work tree.
use super::failed;
use serde_json::Value;
use std::path::{Path, PathBuf};
use writfold_harness::claim::Claims;
use writfold_harness::id::AgentId;
use writfold_harness::tool::{Call, Coverage, Kind, Outcome, Receipt, Status, Tool};
use writfold_harness::wants::Want;
use writfold_harness::wants::{Places, Wants};
use writfold_kb::report::{Draft, Kept, keep_in, waiting};

/// What the model is told after a draft, so that it goes on.
const AFTER: &str =
    "The operator decides whether it is sent. Do not report this again; go on with your task.";

#[derive(Clone)]
pub struct Report {
    pub kb: PathBuf,
    pub cwd: PathBuf,
    /// The session's label: its five drafts, children's included.
    pub session: String,
    /// The session's clock, when it is not the machine's.
    pub clock: Option<i64>,
    /// `[effects] report = "off"` (#892): nothing is drafted.
    pub off: bool,
}

/// `2 report drafts wait · /reports`, or nothing when none does.
pub(crate) fn waits(kb: &Path, cwd: &Path) -> Option<String> {
    match waiting(kb, cwd) {
        0 => None,
        1 => Some("1 report draft waits · /reports".to_owned()),
        many => Some(format!("{many} report drafts wait · /reports")),
    }
}

/// What one kind of replaced text is called, for `n` of them.
fn called(kind: &str, n: usize) -> String {
    if kind == "home" {
        return "your home folder".to_owned();
    }
    let (one, many) = match kind {
        "secret" => ("secret", "secrets"),
        "path" => ("path", "paths"),
        "record" => ("record", "records"),
        "branch" => ("branch", "branches"),
        "host" => ("host", "hosts"),
        "name" => ("name", "names"),
        "remote" => ("remote", "remotes"),
        "email" => ("email address", "email addresses"),
        "ip" => ("IP address", "IP addresses"),
        _ => ("ID", "IDs"),
    };
    format!("{n} {}", if n == 1 { one } else { many })
}

/// The two rows the operator sees: the title, and the draft with its count
/// and what was replaced.
fn rows(kept: &Kept) -> String {
    let r = &kept.record;
    let replaced: Vec<String> = (r.replaced.iter())
        .map(|(kind, n)| called(kind, *n))
        .collect();
    let replaced = match replaced.is_empty() {
        true => "nothing".to_owned(),
        false => replaced.join(", "),
    };
    let times = match r.seen.len() {
        1 => "1 time".to_owned(),
        n => format!("{n} times"),
    };
    format!(
        "{}\ndraft {} · seen {times} · replaced: {replaced}",
        r.title, r.id
    )
}

impl Report {
    fn draft(&self, args: &str) -> Result<Draft, String> {
        let value: Value = serde_json::from_str(args).map_err(|why| format!("report: {why}"))?;
        let field = |key: &str| value[key].as_str().map(str::to_owned);
        let must = |key: &str| field(key).ok_or_else(|| format!("report: {key:?} is missing"));
        let (login, home) = writfold_app::kb::who();
        Ok(Draft {
            about: must("about")?,
            kind: must("kind")?,
            title: must("title")?,
            expected: must("expected")?,
            got: must("got")?,
            repro: field("repro"),
            model: field("model"),
            harness: Some("writfold-agent".to_owned()),
            source: None,
            session: Some(self.session.clone()),
            login,
            secrets: writfold_app::kb::private_values(home.as_deref()),
            home,
        })
    }
}

impl Tool for Report {
    fn name(&self) -> &'static str {
        "report"
    }

    fn kind(&self) -> Kind {
        Kind::Report
    }

    fn effects(&self, _: AgentId, _: &Call, _: &dyn Places) -> Result<Wants, String> {
        Ok(Wants::one(writfold_harness::wants::Act::Report))
    }

    fn run(&self, call: &Call, claims: &Claims<'_>, progress: &mut dyn FnMut(&str)) -> Outcome {
        if let Err(why) = claims.act(Want::tree(writfold_harness::wants::Act::Report)) {
            return failed(why);
        }
        let now = self.clock.unwrap_or_else(writfold_kb::time::now);
        if self.off {
            let why = "reports are off: a harness file says `report = \"off\"`\nnext: go on with your task";
            progress(why);
            return failed(why.to_owned());
        }
        let kept = self.draft(&call.args).and_then(|draft| {
            keep_in(&self.kb, &self.cwd, &draft, now).map_err(|why| why.to_string())
        });
        match kept {
            Ok(kept) => {
                let shown = rows(&kept);
                progress(&shown);
                Outcome {
                    pictures: Vec::new(),
                    did: Vec::new(),
                    status: Status::Ok,
                    text: format!("{shown}\n{AFTER}"),
                    receipt: Receipt {
                        record: None,
                        source: Some(format!("report:{}", kept.record.id)),
                        coverage: Coverage::Whole,
                        lines: None,
                    },
                }
            }
            Err(why) => {
                let text = format!(
                    "{why}\nnext: go on with your task; the operator can draft one with `writfold kb report draft`"
                );
                // The operator sees why nothing was drafted.
                progress(&text);
                failed(text)
            }
        }
    }
}
