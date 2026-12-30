//! What each verb does, for a host that offers the verbs to an agent
//! (#1713): whether it reads or writes the KB, which files its line names,
//! and whether it is kept from the agent, and why. Each `match` names every
//! variant, so a new verb does not build until it has a row. Tested, not
//! proved: nothing here decides; the host's authority does.
use super::Verb;
use crate::agents::AgentVerb;
use crate::deliver::DeliverVerb;
use crate::delta::DeltaVerb;
use crate::gate::{GateVerb, checklist::Rows};
use crate::guard::GuardVerb;
use crate::plan::PlanVerb;
use crate::proposal::{ProposalVerb, Store};
use crate::stale::checker::verb::CheckerVerb;
use crate::write::Write;
use std::path::Path;

/// Whether an agent is offered a verb, and as what.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Hold {
    /// It reads the KB and writes nothing.
    Reads,
    /// It writes into the KB or the clone's state, or starts a gate.
    Writes,
    /// It is not offered.
    Withheld(Withheld),
}

/// Why a verb is not offered, and the step to take instead.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Withheld {
    pub why: &'static str,
    pub next: &'static str,
}

/// A file a line names, which the verb reads.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Named<'a> {
    /// As the line names it, against the request's folder.
    File(&'a Path),
    /// A path of the repository `cite make` pins.
    Cited { repo: &'a str, path: &'a str },
}

/// One verb's row.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Offer<'a> {
    pub hold: Hold,
    pub named: Vec<Named<'a>>,
    /// The line starts the KB's checkers.
    pub checks: bool,
}

/// Where a verb keeps who did it (`--by`).
#[derive(Debug)]
pub enum Author<'a> {
    /// The line must name one.
    Required(&'a mut String),
    /// The line may.
    Optional(&'a mut Option<String>),
}

const fn kept(why: &'static str, next: &'static str) -> Hold {
    Hold::Withheld(Withheld { why, next })
}

const SITES: Hold = kept(
    "the harness asks its sites itself",
    "none: the call is judged as it is made",
);
const OPERATOR: &str = "it sets up or rebuilds what the session stands on";
/// The next step of a verb that is the operator's.
pub const SHELL: &str = "the operator runs it in a shell";
const UNDECIDED: Hold = kept(
    "it is not decided yet whether an agent is offered it",
    SHELL,
);
const REPORTS: Hold = kept("reports have a tool of their own", "use the `report` tool");
const STDIN: Hold = kept(
    "`--from -` reads standard input, and the kb tool has none",
    "name a file",
);

fn row(hold: Hold) -> Offer<'static> {
    Offer {
        hold,
        named: Vec::new(),
        checks: false,
    }
}

/// [`row`] for a verb that starts the checkers.
fn checking(hold: Hold) -> Offer<'static> {
    Offer {
        checks: true,
        ..row(hold)
    }
}

fn naming<'a>(hold: Hold, named: impl IntoIterator<Item = &'a Path>) -> Offer<'a> {
    Offer {
        hold,
        named: named.into_iter().map(Named::File).collect(),
        checks: false,
    }
}

/// What `lint --records --rename` offers: dry-run reads named paths, `--write` moves files.
fn lint_rename<'a>(paths: &'a [std::path::PathBuf], write: bool) -> Offer<'a> {
    if write {
        row(kept(
            "`lint --records --rename --write` renames KB files on disk",
            "run without `--write` to print `git mv` commands, or run in a shell",
        ))
    } else {
        naming(Hold::Reads, paths.iter().map(|p| p.as_path()))
    }
}

impl Verb {
    /// What the verb is to an agent.
    pub fn offer(&self) -> Offer<'_> {
        match self {
            Verb::At { verb, .. } | Verb::Narrowed { verb, .. } => verb.offer(),
            Verb::Write(write) => written(write),
            Verb::Gate(gate) => gated(gate),
            Verb::Plan(plan) => planned(plan),
            Verb::Deliver(deliver) => delivered(deliver),
            Verb::Proposal(proposal) => proposed(proposal),
            Verb::Guard(GuardVerb::Status | GuardVerb::Ways) => row(Hold::Reads),
            Verb::Guard(GuardVerb::Log { .. }) | Verb::HandoffReceive(_) => {
                row(kept(OPERATOR, SHELL))
            }
            Verb::Checker(CheckerVerb::List) => checking(Hold::Reads),
            // `vocab` is Core's own: no checker is asked.
            Verb::Checker(CheckerVerb::Make { kind, .. }) => match kind.as_str() {
                "vocab" => row(Hold::Reads),
                _ => checking(Hold::Reads),
            },
            Verb::Agent(AgentVerb::Inspect(_)) => row(Hold::Reads),
            Verb::Agent(AgentVerb::Prepare(_)) => row(kept(
                "it writes a package to a folder the line names",
                "`spawn NAME` prepares the invocation in process",
            )),
            Verb::Delta(delta) => row(compared(delta)),
            // `--manifest` writes the file it names (#1074).
            Verb::Impact {
                manifest: Some(_), ..
            } => row(kept(
                "`--manifest` writes a file the line names",
                "leave it out, or run the line in a shell",
            )),
            Verb::Lint {
                paths,
                rename: Some(write),
                ..
            } => lint_rename(paths, *write),
            Verb::Lint { paths, .. } => naming(Hold::Reads, paths.iter().map(|p| p.as_path())),
            other => other.offer_tail(),
        }
    }

    fn offer_tail(&self) -> Offer<'_> {
        match self {
            Verb::VocabFmt {
                stdout,
                check,
                toml,
            } if !(*stdout || *check || *toml) => row(Hold::Writes),
            Verb::VocabFmt { .. }
            | Verb::Policy(_)
            | Verb::Brief { .. }
            | Verb::Context { .. }
            | Verb::Path { .. }
            | Verb::VocabNext { .. }
            | Verb::Why { .. }
            | Verb::Find { .. }
            | Verb::FindWhere { .. }
            | Verb::FindEach { .. }
            | Verb::RunsIdle { .. }
            | Verb::Status { .. }
            | Verb::Impact { manifest: None, .. }
            | Verb::Uses { .. }
            | Verb::Timeline { .. }
            | Verb::IndexStatus
            | Verb::Runs { .. }
            | Verb::Resume { .. }
            | Verb::Packet { .. }
            | Verb::Vocab { .. }
            | Verb::VocabSince { .. } => row(Hold::Reads),
            Verb::Snapshots(v) => snapshots(v),
            Verb::Stale {
                offline: false,
                cached: false,
                ..
            }
            | Verb::Check { .. } => checking(Hold::Reads),
            Verb::Stale { .. } => row(Hold::Reads),
            Verb::StaleRecord { .. } => checking(Hold::Writes),
            Verb::Attach { .. } => row(Hold::Writes),
            Verb::Init(_)
            | Verb::Migrate { .. }
            | Verb::Sync(_)
            | Verb::IndexRebuild
            | Verb::IndexVerify => row(kept(OPERATOR, SHELL)),
            Verb::Report(_) => row(REPORTS),
            _ => row(UNDECIDED),
        }
    }

    /// Who the verb says did it; none for a verb that names nobody.
    pub fn author(&mut self) -> Option<Author<'_>> {
        match self {
            Verb::At { verb, .. } | Verb::Narrowed { verb, .. } => verb.author(),
            Verb::Write(write) => written_by(write),
            Verb::Gate(gate) => gated_by(gate),
            Verb::Plan(plan) => planned_by(plan),
            Verb::Deliver(deliver) => delivered_by(deliver),
            // `agent prepare` and `report` take a `--by` and are withheld.
            Verb::Agent(AgentVerb::Inspect(_) | AgentVerb::Prepare(_))
            | Verb::Report(_)
            | Verb::Proposal(_)
            | Verb::Brief { .. }
            | Verb::Context { .. }
            | Verb::Path { .. }
            | Verb::VocabNext { .. }
            | Verb::Why { .. }
            | Verb::Stale { .. }
            | Verb::StaleRecord { .. }
            | Verb::Find { .. }
            | Verb::FindWhere { .. }
            | Verb::FindEach { .. }
            | Verb::RunsIdle { .. }
            | Verb::Delta(_)
            | Verb::FindEval { .. }
            | Verb::Status { .. }
            | Verb::Impact { .. }
            | Verb::Uses { .. }
            | Verb::Timeline { .. }
            | Verb::IndexStatus
            | Verb::IndexRebuild
            | Verb::IndexVerify
            | Verb::IndexCheck
            | Verb::Runs { .. }
            | Verb::Repos { .. }
            | Verb::Resume { .. }
            | Verb::Packet { .. }
            | Verb::Attach { .. }
            | Verb::Guard(_)
            | Verb::Lint { .. }
            | Verb::Check { .. }
            | Verb::Checker(_)
            | Verb::Init(_)
            | Verb::Migrate { .. }
            | Verb::Sync(_)
            | Verb::Policy(_)
            | Verb::Snapshots(_)
            | Verb::Handoff { .. }
            | Verb::HandoffReceive(_)
            | Verb::Catalog(_)
            | Verb::Vocab { .. }
            | Verb::VocabFmt { .. }
            | Verb::VocabSince { .. } => None,
        }
    }
}

fn written_by(write: &mut Write) -> Option<Author<'_>> {
    match write {
        Write::SetStatus(set) => Some(Author::Optional(&mut set.by)),
        Write::Checkpoint(_)
        | Write::FromDraft(_)
        | Write::Ticket(_)
        | Write::Decision(_)
        | Write::Link(_)
        | Write::Asset(_)
        | Write::Investigation(_)
        | Write::CiteMake(_)
        | Write::Observe(_)
        | Write::CloseIdle(_) => None,
    }
}

fn gated_by(gate: &mut GateVerb) -> Option<Author<'_>> {
    match gate {
        GateVerb::Say(say) => Some(Author::Required(&mut say.by)),
        GateVerb::Cover(cover) => Some(Author::Required(&mut cover.by)),
        GateVerb::CoverBatch(batch) => Some(Author::Required(&mut batch.by)),
        GateVerb::SetAside(aside) => Some(Author::Required(&mut aside.by)),
        GateVerb::Run { .. }
        | GateVerb::Status { .. }
        | GateVerb::Verify { .. }
        | GateVerb::Lines { .. } => None,
    }
}

fn planned_by(plan: &mut PlanVerb) -> Option<Author<'_>> {
    match plan {
        PlanVerb::Revise { by, .. } | PlanVerb::Skip { by, .. } | PlanVerb::Repin { by, .. } => {
            Some(Author::Required(by))
        }
        PlanVerb::Compare(_)
        | PlanVerb::Set { .. }
        | PlanVerb::Use { .. }
        | PlanVerb::Status { .. }
        | PlanVerb::Again { .. }
        | PlanVerb::Advance { .. } => None,
    }
}

fn delivered_by(deliver: &mut DeliverVerb) -> Option<Author<'_>> {
    match deliver {
        DeliverVerb::Say { by, .. }
        | DeliverVerb::Withdraw { by, .. }
        | DeliverVerb::Posted { by, .. } => Some(Author::Required(by)),
        DeliverVerb::Prepare(_)
        | DeliverVerb::Check { .. }
        | DeliverVerb::Status { .. }
        | DeliverVerb::Payload { .. }
        | DeliverVerb::Match { .. }
        | DeliverVerb::Modes { .. } => None,
    }
}

fn snapshots(v: &crate::store::snapshots_check::SnapshotsVerb) -> Offer<'_> {
    let crate::store::snapshots_check::SnapshotsVerb::Check(check) = v;
    if check.out.is_some() {
        row(kept(
            "`--out` writes a file the line names",
            "leave it out, or run the line in a shell",
        ))
    } else {
        naming(Hold::Reads, [check.owed.as_path()])
    }
}

fn written(write: &Write) -> Offer<'_> {
    match write {
        Write::CiteMake(make) => Offer {
            hold: Hold::Reads,
            named: vec![Named::Cited {
                repo: &make.repo,
                path: &make.path,
            }],
            checks: false,
        },
        Write::Observe(observe) => naming(Hold::Writes, observe.snapshot.as_ref().map(Path::new)),
        Write::Checkpoint(_)
        | Write::FromDraft(_)
        | Write::Ticket(_)
        | Write::Decision(_)
        | Write::Link(_)
        | Write::Asset(_)
        | Write::Investigation(_)
        | Write::SetStatus(_)
        | Write::CloseIdle(_) => row(Hold::Writes),
    }
}

fn gated(gate: &GateVerb) -> Offer<'_> {
    match gate {
        GateVerb::Status { .. } | GateVerb::Lines { .. } => row(Hold::Reads),
        GateVerb::CoverBatch(batch) => match &batch.from {
            Rows::Stdin => row(STDIN),
            Rows::File(file) => naming(Hold::Writes, [file.as_path()]),
        },
        GateVerb::Run { .. }
        | GateVerb::Verify { .. }
        | GateVerb::Say(_)
        | GateVerb::Cover(_)
        | GateVerb::SetAside(_) => row(Hold::Writes),
    }
}

fn planned(plan: &PlanVerb) -> Offer<'_> {
    match plan {
        PlanVerb::Compare(_) | PlanVerb::Status { .. } => row(Hold::Reads),
        PlanVerb::Set { from, .. } => match from {
            Some(from) if from.as_os_str() == "-" => row(STDIN),
            from => naming(Hold::Writes, from.as_ref().map(|p| p.as_path())),
        },
        PlanVerb::Use { .. }
        | PlanVerb::Revise { .. }
        | PlanVerb::Again { .. }
        | PlanVerb::Advance { .. }
        | PlanVerb::Skip { .. }
        | PlanVerb::Repin { .. } => row(Hold::Writes),
    }
}

/// The files `--from FILE` or each `--part NAME=FILE` names.
fn carried<'a>(hold: Hold, from: &'a Path, parts: &'a [(String, std::path::PathBuf)]) -> Offer<'a> {
    if from.as_os_str() == "-" {
        return row(STDIN);
    }
    let whole = (!from.as_os_str().is_empty()).then_some(from);
    naming(
        hold,
        whole.into_iter().chain(parts.iter().map(|p| p.1.as_path())),
    )
}

fn delivered(deliver: &DeliverVerb) -> Offer<'_> {
    match deliver {
        DeliverVerb::Prepare(p) => carried(Hold::Writes, &p.from, &p.parts),
        DeliverVerb::Match { from, parts, .. } => carried(Hold::Reads, from, parts),
        DeliverVerb::Check { .. } => row(kept(
            "checking a candidate is the `deliver` tool",
            "call `deliver` with the candidate",
        )),
        DeliverVerb::Payload { to: Some(_), .. } => row(kept(
            "`--to` writes a file the line names",
            "leave it out to read the payload",
        )),
        DeliverVerb::Status { .. }
        | DeliverVerb::Payload { to: None, .. }
        | DeliverVerb::Modes { .. } => row(Hold::Reads),
        DeliverVerb::Say { .. } | DeliverVerb::Withdraw { .. } | DeliverVerb::Posted { .. } => {
            row(Hold::Writes)
        }
    }
}

fn proposed(proposal: &ProposalVerb) -> Offer<'_> {
    row(match proposal {
        ProposalVerb::Propose(p) if p.store == Some(Store::Tracked) => kept(
            "`--tracked` writes under .writfold/, whose files the session pinned at its start",
            "leave `--tracked` out; the proposal is queued locally",
        ),
        ProposalVerb::Propose(_) | ProposalVerb::Alias(_) => Hold::Writes,
        ProposalVerb::List | ProposalVerb::Show { .. } => Hold::Reads,
        ProposalVerb::Accept { .. } | ProposalVerb::Drop { .. } => kept(
            "review of the queue is a person's",
            "the operator runs it; a decision you are sure of is `record decision`",
        ),
    })
}

fn compared(delta: &DeltaVerb) -> Hold {
    match delta {
        DeltaVerb::Mark(_) => Hold::Writes,
        DeltaVerb::SinceMark(_) | DeltaVerb::Since(_) => Hold::Reads,
        DeltaVerb::Narrowed(delta, _) => compared(delta),
    }
}

/// The lines `writfold kb` reads itself, which are no [`Verb`]; none for
/// any other line.
pub fn withheld_line(words: &[String]) -> Option<Withheld> {
    let word = |at: usize| words.get(at).map(String::as_str);
    let hold = match (word(0), word(1)) {
        (Some("hook"), _) | (Some("guard"), Some("check" | "record" | "selftest")) => SITES,
        (Some("export"), _) => kept(OPERATOR, SHELL),
        _ => return None,
    };
    match hold {
        Hold::Withheld(withheld) => Some(withheld),
        Hold::Reads | Hold::Writes => None,
    }
}
