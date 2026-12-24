//! Tools: what a model may ask for, and what comes back.
//!
//! A tool's result is not bare text. It names the record the host wrote
//! for it and how much of the subject it covers, in the words Core's verbs
//! already print (`coverage=`, a source pin, what is left).
use crate::did::Did;
use crate::id::{AgentId, CallId};
use writfold_core::{
    extent::Lines,
    native::{
        grants::Grants,
        run::{Approved, Worker},
    },
};

/// The kind of effect a call has. Guard rules are written against kinds,
/// so one policy covers every tool of a kind and both hosts.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Read,
    Write,
    Shell,
    Kb,
    Skill,
    Spawn,
    Mail,
    Deliver,
    Publish,
    /// A web page fetched by the host through the crawler's fetch path (#677).
    Web,
    /// A question to the operator (`ask`, #549). It has no adapter: the
    /// operator is its worker and the engine its host.
    Ask,
    /// A report about the tool, drafted by the host on this machine
    /// (`report`, #889). It writes one file outside the work tree and sends
    /// nothing.
    Report,
}

impl Kind {
    /// The kind Core's neutral event (`writfold-event/1`) carries.
    pub fn event_kind(self) -> &'static str {
        match self {
            Kind::Read => "file.read",
            Kind::Write => "file.write",
            Kind::Shell | Kind::Kb | Kind::Publish => "shell",
            Kind::Skill => "skill",
            Kind::Spawn => "spawn",
            Kind::Mail | Kind::Deliver | Kind::Ask | Kind::Web | Kind::Report => "tool",
        }
    }
}

/// One requested call. The model supplies `tool`, `subject` and `args`;
/// the host supplies everything else.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Call {
    pub id: CallId,
    pub agent: AgentId,
    pub tool: String,
    pub kind: Kind,
    /// What the call is about: a path, a command line, a name.
    pub subject: String,
    pub args: String,
    /// The host found it needs the network ([`crate::event::Wanted::net`]).
    pub net: bool,
    /// The folders it asks for, resolved ([`crate::event::Wanted::shows`]).
    pub shows: Vec<crate::event::Shown>,
}

/// How a call ended. `Lost` is neither success nor failure: the call may
/// have run.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Status {
    Ok,
    Error,
    Lost,
}

/// How much of the subject a result covers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Coverage {
    Whole,
    /// Part of it, with how many units (lines, rows) were left out.
    Partial {
        left: u64,
    },
    Unknown,
}

/// The record a result stands on.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Receipt {
    /// The Core record the host wrote: a ledger line, a gate receipt, a
    /// candidate. `None` until the post-tool site has recorded it.
    pub record: Option<String>,
    /// The pinned source, as a citation: a path at a commit with lines.
    pub source: Option<String>,
    pub coverage: Coverage,
    /// What a read returned of its file's lines, as the tool counted them;
    /// the ledger line carries it (Core's `writfold_read_lines`).
    pub lines: Option<Lines>,
}

/// What a tool returned.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Outcome {
    pub status: Status,
    pub text: String,
    pub receipt: Receipt,
    /// What it did, each stated in `text` too.
    pub did: Vec<Did>,
}

impl Outcome {
    /// The trailer every result ends with, in Core's vocabulary.
    pub fn trailer(&self) -> String {
        // A result about a task names it and its state (#989).
        if let Some(task) = (self.receipt.source.as_deref()).filter(|s| s.starts_with("task=")) {
            let coverage = match self.receipt.coverage {
                Coverage::Whole => "complete",
                Coverage::Partial { .. } => "partial",
                Coverage::Unknown => "none",
            };
            return format!("# {task} coverage={coverage}");
        }
        let coverage = match self.receipt.coverage {
            Coverage::Whole => "coverage=complete".to_owned(),
            Coverage::Partial { left } => format!("coverage=partial left={left}"),
            Coverage::Unknown => "coverage=unknown".to_owned(),
        };
        let source = self.receipt.source.as_deref().unwrap_or("none");
        let record = self.receipt.record.as_deref().unwrap_or("unrecorded");
        format!("# {coverage} source={source} record={record}")
    }
}

impl Receipt {
    /// `task=N state=S coverage=complete|partial|none`, after the `# `.
    fn of_task(rest: &str) -> Option<Receipt> {
        let (source, coverage) = rest.rsplit_once(" coverage=")?;
        let coverage = match coverage {
            "complete" => Coverage::Whole,
            "partial" => Coverage::Partial { left: 0 },
            "none" => Coverage::Unknown,
            _ => return None,
        };
        let (id, state) = source.strip_prefix("task=")?.split_once(" state=")?;
        let named = id.parse::<u64>().is_ok() && !state.is_empty() && !state.contains(' ');
        named.then(|| Receipt {
            record: None,
            source: Some(source.to_owned()),
            coverage,
            lines: None,
        })
    }

    /// A trailer read back (`# coverage=complete|partial left=N|unknown
    /// source=S record=R`, the grammar [`Outcome::trailer`] writes); `None`
    /// for any other line. `source=none` and `record=unrecorded` read as
    /// absent. The line counts are not in the trailer.
    pub fn parse(line: &str) -> Option<Receipt> {
        let rest = line.strip_prefix("# ")?;
        if rest.starts_with("task=") {
            return Self::of_task(rest);
        }
        let mut words = rest.split(' ');
        let coverage = match words.next()? {
            "coverage=complete" => Coverage::Whole,
            "coverage=unknown" => Coverage::Unknown,
            "coverage=partial" => {
                let left = words.next()?.strip_prefix("left=")?.parse().ok()?;
                Coverage::Partial { left }
            }
            _ => return None,
        };
        let source = words.next()?.strip_prefix("source=")?;
        let record = words.next()?.strip_prefix("record=")?;
        if words.next().is_some() {
            return None;
        }
        Some(Receipt {
            record: (record != "unrecorded").then(|| record.to_owned()),
            source: (source != "none").then(|| source.to_owned()),
            coverage,
            lines: None,
        })
    }
}

/// What a call runs with (#1202): the grants its agent held when the engine
/// let it go, with write as its tree allows, and whether the operator said
/// yes to this very call. A tool has no grants of its own.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rights {
    pub held: Grants,
    pub answered: bool,
}

impl Rights {
    /// What a command is admitted on (`native::run::admit`), in the
    /// foreground or left running: nothing else says who its worker is, what
    /// it holds or what was approved. `cleared` says a standing or an
    /// approval let the call's reach pass.
    pub fn admitted_on(self, cleared: bool) -> (Worker, Grants, Approved) {
        let Self { held, answered } = self;
        // Write is the agent's own, or the operator's yes to this very call.
        // The network also needs the clearance, and leaving the sandbox is
        // both at once.
        let approved = Approved {
            write: answered,
            network: answered || (cleared && held.network),
            folders: answered || cleared,
            outside: answered || (cleared && held.write && held.network),
        };
        // Every agent that may use the shell may run a command; what it may
        // change is its grants' word. The network is never the grant alone:
        // a standing or the operator cleared it as well.
        let held = Grants {
            network: false,
            ..held
        };
        (Worker::Writer, held, approved)
    }
}

/// A tool adapter. It performs one effect of its declared kind and
/// nothing else; it never decides whether it may run.
pub trait Tool: Sync {
    fn name(&self) -> &'static str;
    fn kind(&self) -> Kind;
    /// Run the call. `progress` receives output as it is produced; it is a
    /// view of the work, never the evidence.
    fn run(&self, call: &Call, progress: &mut dyn FnMut(&str)) -> Outcome;
    /// The operator stopped the call while it ran (#529): end the work it
    /// started, every descendant included. Called from the edge's
    /// supervisor, possibly while [`Tool::run`] is blocked on another
    /// thread, so it takes `&self` and must not wait for `run`. A tool with
    /// nothing running has nothing to do.
    fn cancel(&self, _call: &Call) {}
    /// The caller's rights for this exact call, given just before
    /// [`Tool::run`]. A tool whose effect they bound refuses a call that
    /// was given none.
    fn rights(&self, _call: &Call, _rights: Rights) {}
    /// The operator's approval cleared this exact call: the engine only
    /// dispatches a call above standing after one, or after a standing the
    /// operator holds. Called just before [`Tool::run`] for that call.
    fn approve(&self, _call: &Call) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trailer_names_coverage_source_and_record() {
        let outcome = Outcome {
            did: Vec::new(),
            status: Status::Ok,
            text: String::new(),
            receipt: Receipt {
                record: None,
                source: Some("src/a.rs@1a2b3c#L1-L4".into()),
                coverage: Coverage::Partial { left: 180 },
                lines: None,
            },
        };
        assert_eq!(
            outcome.trailer(),
            "# coverage=partial left=180 source=src/a.rs@1a2b3c#L1-L4 record=unrecorded"
        );
    }

    #[test]
    fn a_trailer_reads_back_as_it_was_written() {
        for coverage in [
            Coverage::Whole,
            Coverage::Partial { left: 3 },
            Coverage::Unknown,
        ] {
            for (record, source) in [(None, None), (Some("ledger:s#1"), Some("a.rs@1a2b#L1-L2"))] {
                let receipt = Receipt {
                    record: record.map(str::to_owned),
                    source: source.map(str::to_owned),
                    coverage,
                    lines: None,
                };
                let outcome = Outcome {
                    did: Vec::new(),
                    status: Status::Ok,
                    text: String::new(),
                    receipt: receipt.clone(),
                };
                assert_eq!(Receipt::parse(&outcome.trailer()), Some(receipt));
            }
        }
        assert_eq!(Receipt::parse("# coverage=partial source=a record=b"), None);
        assert_eq!(
            Receipt::parse("# coverage=complete source=a record=b extra"),
            None
        );
        assert_eq!(Receipt::parse("coverage=complete source=a record=b"), None);
    }

    #[test]
    fn every_kind_maps_to_a_neutral_event_kind() {
        let kinds = [
            Kind::Read,
            Kind::Write,
            Kind::Shell,
            Kind::Kb,
            Kind::Skill,
            Kind::Spawn,
            Kind::Mail,
            Kind::Ask,
            Kind::Deliver,
            Kind::Publish,
            Kind::Web,
            Kind::Report,
        ];
        for kind in kinds {
            assert!(
                ["file.read", "file.write", "shell", "skill", "spawn", "tool"]
                    .contains(&kind.event_kind())
            );
        }
    }
}

#[cfg(test)]
mod task_trailer {
    use super::*;

    #[test]
    fn a_result_about_a_task_names_it_and_reads_back() {
        for (coverage, word) in [
            (Coverage::Unknown, "none"),
            (Coverage::Partial { left: 0 }, "partial"),
            (Coverage::Whole, "complete"),
        ] {
            let receipt = Receipt {
                record: None,
                source: Some("task=1 state=running".into()),
                coverage,
                lines: None,
            };
            let outcome = Outcome {
                did: Vec::new(),
                status: Status::Ok,
                text: String::new(),
                receipt: receipt.clone(),
            };
            let trailer = outcome.trailer();
            assert_eq!(trailer, format!("# task=1 state=running coverage={word}"));
            assert_eq!(Receipt::parse(&trailer), Some(receipt));
        }
        assert_eq!(Receipt::parse("# task=x state=running coverage=none"), None);
    }
}
