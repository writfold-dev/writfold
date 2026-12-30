//! Tools: what a model may ask for, and what comes back.
//!
//! A tool's result is not bare text. It names the record the host wrote
//! for it and how much of the subject it covers, in the words Core's verbs
//! already print (`coverage=`, a source pin, what is left).
pub mod claim;
pub mod class;
pub mod picture;
pub mod withhold;
pub use class::{ResultClass, asked_right};
pub use picture::{AttachedDetail, AttachedRow, Picture, TakenOut};
pub use withhold::{TextWithheld, WithheldEntry};

use crate::did::Did;
use crate::id::{AgentId, CallId};
use crate::wants::{Act, At, Places, Want, Wants};
use claim::{Claims, Judge};
use writfold_core::extent::Lines;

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
    /// One local commit, made by the host (`commit`, #853). Its subject is
    /// the message's first line.
    Commit,
    /// A web page fetched by the host through the crawler's fetch path (#677).
    Web,
    /// A question to the operator (`ask`, #549). It has no adapter: the
    /// operator is its worker and the engine its host.
    Ask,
    /// A report about the tool, drafted by the host on this machine
    /// (`report`, #889). It writes one file outside the work tree and sends
    /// nothing.
    Report,
    /// A new branch and its worktree beside a repository, made by the host
    /// (`worktree`, #1294); the operator is asked for each.
    Worktree,
    /// One local branch pushed to one remote by the host (`push`, #858),
    /// never forced and with every hook off.
    Push,
    /// One fast-forward of a checked-out branch to a local commit, made by
    /// the host (`forward`, #1313) with hooks off.
    Forward,
}

impl Kind {
    /// The kind Core's neutral event (`writfold-event/1`) carries.
    pub fn event_kind(self) -> &'static str {
        match self {
            Kind::Read => "file.read",
            Kind::Write => "file.write",
            Kind::Shell
            | Kind::Kb
            | Kind::Publish
            | Kind::Commit
            | Kind::Worktree
            | Kind::Push
            | Kind::Forward => "shell",
            Kind::Skill => "skill",
            Kind::Spawn => "spawn",
            Kind::Mail | Kind::Deliver | Kind::Ask | Kind::Web | Kind::Report => "tool",
        }
    }
}

/// One folder a call asks to have shown.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Shown {
    pub path: String,
    pub write: bool,
    /// The host takes it to hold a sign-in: never granted for a session.
    pub signin: bool,
    /// What the host found about it as a work folder (#1293).
    pub place: writfold_core::native::approval::WorkPlace,
    /// The repositories inside a folder to write, whose Git state stays
    /// read-only in a work folder.
    pub repos: u32,
    /// A folder to write that holds Writfold's own, which is shown empty.
    pub own: bool,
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
    pub shows: Vec<Shown>,
    /// The commit it would make ([`crate::event::Wanted::commit`]).
    pub commit: Option<Box<crate::event::PlannedCommit>>,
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

/// The project's harness file, as a person would name it.
pub const PROJECT_FILE: &str = "this project's .writfold/harness.toml";

/// What a tool returned.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Outcome {
    pub status: Status,
    pub text: String,
    pub receipt: Receipt,
    /// What it did, each stated in `text` too.
    pub did: Vec<Did>,
    /// Pictures returned beside `text` (metadata only, never raw bytes; #1593).
    pub pictures: Vec<Picture>,
}

impl Outcome {
    /// The trailer every result ends with, in Core's vocabulary.
    pub fn trailer(&self) -> String {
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
    /// A trailer read back (`# coverage=complete|partial left=N|unknown
    /// source=S record=R`, the grammar [`Outcome::trailer`] writes); `None`
    /// for any other line. `source=none` and `record=unrecorded` read as
    /// absent. The line counts are not in the trailer.
    pub fn parse(line: &str) -> Option<Receipt> {
        let rest = line.strip_prefix("# ")?;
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

/// What a call was judged to hold (#1350): what the engine hands a tool
/// whose effect it bounds. A tool has no grants of its own.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Allowed {
    /// The effects of the call that passed.
    pub held: Vec<Want>,
    /// What it would also have used and a `no` took away, and whose.
    pub dropped: Vec<Dropped>,
    /// Whether the calling agent holds write in its tree (#1202, #1353).
    pub may_write: bool,
    /// The operator said yes to this very call.
    pub answered: bool,
    /// The call was judged in open: nothing is asked of it.
    pub open: bool,
    /// The rights the mode held without asking, under the mode's name,
    /// each by the name a harness file gives it.
    pub unasked: Vec<(writfold_core::native::approval::Mode, &'static str)>,
    /// What a claim the call does not hold is judged by (#1430).
    pub judge: Judge,
}

impl Allowed {
    /// What the host's own verb holds: `held` and nothing more. No grant,
    /// and a claim of anything else is refused.
    pub fn host(held: Vec<Want>) -> Self {
        Allowed {
            held,
            dropped: Vec::new(),
            may_write: false,
            answered: false,
            open: false,
            unasked: Vec::new(),
            judge: Judge::default(),
        }
    }

    /// Whether an effect of `act` at `at` is held.
    pub fn holds(&self, act: Act, at: At) -> bool {
        (self.held.iter()).any(|want| want.act == act && want.at == at)
    }

    /// Whether an effect of `act` is held, wherever it lies.
    pub fn does(&self, act: Act) -> bool {
        self.held.iter().any(|want| want.act == act)
    }

    /// The session approval that said yes to this very run past the
    /// sandbox, when that is why no box was shown.
    pub fn answered_by(&self) -> Option<u64> {
        self.judge.again.filter(|_| self.free() && !self.open)
    }

    /// The free run: no sandbox.
    pub fn free(&self) -> bool {
        self.holds(Act::Run, At::Guarded)
    }
}

/// An effect a `no` took from a call, and why.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Dropped {
    pub want: Want,
    pub why: Kept,
}

/// Why a command judged in open stays in the sandbox.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Kept {
    /// A file turns this off.
    Off { what: &'static str, by: String },
    /// The agent was not given this.
    Lacks(&'static str),
    /// The project says commands beginning so never run outside.
    Never(String),
}

impl Kept {
    /// The result's first line.
    /// The same, for a call that is not run at all.
    pub fn refused(&self) -> String {
        let line = self.line();
        line.strip_prefix("ran in the sandbox: ")
            .map_or_else(|| line.clone(), str::to_owned)
    }

    pub fn line(&self) -> String {
        match self {
            Kept::Off { what, by } => format!("ran in the sandbox: {by} turns off {what}"),
            Kept::Lacks(what) => format!("ran in the sandbox: this agent was not given {what}"),
            Kept::Never(command) => {
                format!("ran in the sandbox: {PROJECT_FILE} says `{command}` never runs outside it")
            }
        }
    }
}

/// A tool adapter. It performs one effect of its declared kind and
/// nothing else; it never decides whether it may run.
pub trait Tool: Sync {
    fn name(&self) -> &'static str;
    fn kind(&self) -> Kind;
    /// Every effect this call would have (#1350). There is no default. The
    /// host calls it once, when the model's call arrives; an `Err` is why
    /// the call cannot be read, and is its refusal.
    fn effects(&self, agent: AgentId, want: &Call, places: &dyn Places) -> Result<Wants, String>;
    /// Run the call with what it was judged to hold. There is no default,
    /// so every tool has the permit in its hand, and claims each act on it
    /// just before doing it (#1430). A dispatched call reaches its tool
    /// only through [`perform`]; the host's own verbs call [`perform`]
    /// with [`Allowed::host`].
    /// `progress` receives output as it is produced; it is a view of the
    /// work, never the evidence.
    fn run(&self, call: &Call, claims: &Claims<'_>, progress: &mut dyn FnMut(&str)) -> Outcome;
    /// The operator stopped the call while it ran (#529): end the work it
    /// started, every descendant included. Called from the edge's
    /// supervisor, possibly while [`Tool::run`] is blocked on another
    /// thread, so it takes `&self` and must not wait for `run`. A tool with
    /// nothing running has nothing to do.
    fn cancel(&self, _call: &Call) {}
}

/// A call that did not run, and why.
pub(crate) fn failed(text: String) -> Outcome {
    Outcome {
        did: Vec::new(),
        pictures: Vec::new(),
        status: Status::Error,
        text,
        receipt: Receipt {
            record: None,
            source: None,
            coverage: Coverage::Unknown,
            lines: None,
        },
    }
}

/// The one way a dispatched call reaches its tool, the same for all of them:
/// a permit that holds nothing runs nothing, and the result says why. What a
/// `no` took from the permit's optional effects refuses no call: a tool
/// claims such an effect only when it is held, and does without it.
pub fn perform(
    tool: &dyn Tool,
    call: &Call,
    (allowed, places): (&Allowed, &dyn Places),
    progress: &mut dyn FnMut(&str),
) -> Outcome {
    perform_classified(tool, call, (allowed, places), progress).0
}

/// Like [`perform`], returning the closed [`ResultClass`] set where the result
/// was made (#1514).
pub fn perform_classified(
    tool: &dyn Tool,
    call: &Call,
    (allowed, places): (&Allowed, &dyn Places),
    progress: &mut dyn FnMut(&str),
) -> (Outcome, ResultClass) {
    if allowed.held.is_empty() {
        return (
            failed("not run: the call's effects were not judged".into()),
            ResultClass::OtherError,
        );
    }
    let claims = Claims::new(call, allowed, places).declaring(tool);
    let mut outcome = tool.run(call, &claims, progress);
    for fault in claims.faults() {
        let line = format!("writfold: {fault}");
        progress(&line);
        outcome.text = format!("{line}\n{}", outcome.text);
    }
    let class = claims
        .result_class()
        .unwrap_or_else(|| ResultClass::default_for(&outcome));
    (outcome, class)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trailer_names_coverage_source_and_record() {
        let outcome = Outcome {
            did: Vec::new(),
            pictures: Vec::new(),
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
                    pictures: Vec::new(),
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

    /// What a `no` took from a call's optional effects refuses no call.
    #[test]
    fn a_dropped_effect_refuses_no_call() {
        use crate::wants::Unread;

        struct Runs;
        impl Tool for Runs {
            fn name(&self) -> &'static str {
                "runs"
            }
            fn kind(&self) -> Kind {
                Kind::Read
            }
            fn effects(&self, _: AgentId, _: &Call, _: &dyn Places) -> Result<Wants, String> {
                Ok(Wants::one(Act::Read))
            }
            fn run(&self, _: &Call, _: &Claims<'_>, _: &mut dyn FnMut(&str)) -> Outcome {
                Outcome {
                    status: Status::Ok,
                    ..failed("ran".into())
                }
            }
        }
        let mut allowed = Allowed::host(vec![Want::tree(Act::Read)]);
        allowed.dropped.push(Dropped {
            want: Want::tree(Act::Plan),
            why: Kept::Lacks("the plan"),
        });
        let call = Call {
            net: false,
            shows: Vec::new(),
            commit: None,
            id: CallId(1),
            agent: AgentId(1),
            tool: "runs".into(),
            kind: Kind::Read,
            subject: String::new(),
            args: String::new(),
        };
        let done = perform(&Runs, &call, (&allowed, &Unread), &mut |_| {});
        assert_eq!((done.status, done.text.as_str()), (Status::Ok, "ran"));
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
