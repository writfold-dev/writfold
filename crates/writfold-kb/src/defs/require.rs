//! Pure requirement and event-kind vocabulary shared by `guard`, `runs::policy`,
//! and `deliver` (#1395): no IO, no index, no guard dependencies.
use crate::defs::{Check, Spanned, Text};

/// What kind of call an event is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Shell,
    FileWrite,
    FileRead,
    Skill,
    Spawn,
    Tool,
}

pub const KINDS: [&str; 6] = ["shell", "file.write", "file.read", "skill", "spawn", "tool"];

/// The event kinds a `saw:` requirement may name.
pub const SAW_KINDS: [Kind; 5] = [
    Kind::FileRead,
    Kind::Shell,
    Kind::Skill,
    Kind::Spawn,
    Kind::Tool,
];

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Shell => "shell",
            Kind::FileWrite => "file.write",
            Kind::FileRead => "file.read",
            Kind::Skill => "skill",
            Kind::Spawn => "spawn",
            Kind::Tool => "tool",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "shell" => Some(Kind::Shell),
            "file.write" => Some(Kind::FileWrite),
            "file.read" => Some(Kind::FileRead),
            "skill" => Some(Kind::Skill),
            "spawn" => Some(Kind::Spawn),
            "tool" => Some(Kind::Tool),
            _ => None,
        }
    }

    /// The canonical `tool_input` field the kind's subject goes in.
    pub(crate) fn field(self) -> Option<&'static str> {
        match self {
            Kind::Shell => Some("command"),
            Kind::FileWrite | Kind::FileRead => Some("file_path"),
            Kind::Skill => Some("skill"),
            Kind::Spawn => Some("subagent_type"),
            Kind::Tool => None,
        }
    }
}

/// Qualifier on a `saw:` requirement (#371, #1635).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SawQual {
    /// Any completed matching call (`saw:<kind>:<pattern>`).
    Plain,
    /// Whole-file read (`saw:file.read.whole:<glob>`, #371).
    Whole,
    /// Passing shell command with exit 0 (`saw:shell.ok:<words>`, #1635).
    Ok,
}

/// One requirement from the fixed vocabulary.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Require {
    /// The current-run pointer names an open run.
    RunCurrent,
    /// Every gate the run owes for this repository is met.
    GatesMet,
    /// This gate is met.
    Gate(String),
    /// A checkpoint covers every write and shell call this session
    /// recorded since the context was last cut (#474).
    CheckpointFresh,
    /// The session left its session-start mark and its census has no hole
    /// (#745): the proved `census::whole_fact`.
    SitesWhole,
    /// The session's own run finished its plan, a close would pass clean
    /// and the run is still open: unmet (#399, stop rules only).
    ClosedWhenDone,
    /// The plan's current step owes nothing.
    StepMet,
    /// `step.met`, or the current step is a spent loop (#79).
    StepSettled,
    /// Every done step outside superseded rounds still holds (#377).
    PlanFresh,
    /// The session's ledger holds, since the last cut and by this actor,
    /// an event of this kind that the pattern names (#186); with `SawQual::Whole`
    /// (`saw:file.read.whole:`, #371), reads of a file the pattern names
    /// that reach its last line in order; with `SawQual::Ok`
    /// (`saw:shell.ok:`, #1635), a matching shell command that exited 0.
    Saw(Kind, String, SawQual),
    /// Every KB record of this clone is on the upstream its branch tracks,
    /// as last fetched or pushed (#243).
    Published,
    /// Never met (#247): a matched rule always takes its action. The
    /// constant fact `Unmet` (`Calculus.no_never_passes`).
    Never,
    /// The current run holds an invocation of this agent profile with no
    /// report yet (#250).
    Prepared(String),
    /// Every live delivery candidate of the current run (of this mode,
    /// when one is named) is ready (#475): met only when the run's
    /// candidates were all read, unmet by one that is not ready.
    DeliveryReady(Option<String>),
    /// A KB record must stand as settled (gate-verified receipt or
    /// operator-settled / kept) at matching cited subject bytes (#1888,
    /// `FlowCalculus.settled`). Model findings never meet this requirement.
    RecordSettled(String),
}

impl Require {
    /// The requirement as a rule writes it.
    pub fn name(&self) -> String {
        match self {
            Require::RunCurrent => "run.current".into(),
            Require::Published => "kb.published".into(),
            Require::Never => "never".into(),
            Require::Prepared(p) => format!("invocation.prepared:{p}"),
            Require::DeliveryReady(None) => "delivery.ready".into(),
            Require::DeliveryReady(Some(m)) => format!("delivery.ready:{m}"),
            Require::GatesMet => "gates.met".into(),
            Require::CheckpointFresh => "checkpoint.fresh".into(),
            Require::SitesWhole => "sites.whole".into(),
            Require::ClosedWhenDone => "run.closed-when-done".into(),
            Require::StepMet => "step.met".into(),
            Require::StepSettled => "step.settled".into(),
            Require::PlanFresh => "plan.fresh".into(),
            Require::Gate(id) => format!("gate:{id}"),
            Require::RecordSettled(id) => format!("record.settled:{id}"),
            Require::Saw(kind, pattern, SawQual::Whole) => {
                format!("saw:{}.whole:{pattern}", kind.name())
            }
            Require::Saw(kind, pattern, SawQual::Ok) => {
                format!("saw:{}.ok:{pattern}", kind.name())
            }
            Require::Saw(kind, pattern, SawQual::Plain) => {
                format!("saw:{}:{pattern}", kind.name())
            }
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "run.current" => Some(Require::RunCurrent),
            "kb.published" => Some(Require::Published),
            "never" => Some(Require::Never),
            "gates.met" => Some(Require::GatesMet),
            "checkpoint.fresh" => Some(Require::CheckpointFresh),
            "sites.whole" => Some(Require::SitesWhole),
            "run.closed-when-done" => Some(Require::ClosedWhenDone),
            "delivery.ready" => Some(Require::DeliveryReady(None)),
            _ if text.starts_with("delivery.ready:") => text
                .strip_prefix("delivery.ready:")
                .filter(|m| crate::write::is_slug(m))
                .map(|m| Require::DeliveryReady(Some(m.to_owned()))),
            "step.met" => Some(Require::StepMet),
            "step.settled" => Some(Require::StepSettled),
            "plan.fresh" => Some(Require::PlanFresh),
            _ if text.starts_with("saw:") => saw(text),
            _ if text.starts_with("invocation.prepared:") => text
                .strip_prefix("invocation.prepared:")
                .filter(|p| crate::write::is_slug(p))
                .map(|p| Require::Prepared(p.to_owned())),
            _ if text.starts_with("record.settled:") => text
                .strip_prefix("record.settled:")
                .filter(|id| {
                    !id.is_empty()
                        && id.bytes().all(|b| {
                            b.is_ascii_alphanumeric()
                                || matches!(b, b'-' | b'_' | b'.' | b'/' | b':')
                        })
                })
                .map(|id| Require::RecordSettled(id.to_owned())),
            _ => text
                .strip_prefix("gate:")
                .filter(|id| crate::write::is_slug(id))
                .map(|id| Require::Gate(id.to_owned())),
        }
    }
}

/// `saw:<kind>:<pattern>`, with a kind of [`SAW_KINDS`] and a pattern
/// that names something; `saw:file.read.whole:<glob>` asks for the whole;
/// `saw:shell.ok:<words>` asks for a matching shell command that exited 0.
fn saw(text: &str) -> Option<Require> {
    let (kind, pattern) = text.strip_prefix("saw:")?.split_once(':')?;
    let (kind, qual) = match kind {
        "file.read.whole" => ("file.read", SawQual::Whole),
        "shell.ok" => ("shell", SawQual::Ok),
        other => (other, SawQual::Plain),
    };
    let kind = Kind::parse(kind).filter(|k| SAW_KINDS.contains(k))?;
    let pattern = pattern.trim();
    (!pattern.is_empty()).then(|| Require::Saw(kind, pattern.to_owned(), qual))
}

/// Whether a tool name in a guarding list is a name, or a name ending in
/// one `*`.
pub fn tool_pattern(name: &str) -> bool {
    match name.strip_suffix('*') {
        Some(rest) => !rest.contains('*'),
        None => !name.contains('*'),
    }
}

/// Whether each tool name of a list is well formed: in a guarding list
/// (`patterns`), a `*` only as the last character, which takes every name
/// that begins with the rest; in a pass list (`local_tools`), no `*` at
/// all, since a pass list would then pass a tool nobody has looked at.
pub fn tool_names(c: &mut Check<'_>, key: &str, names: &[Spanned<Text>], patterns: bool) -> bool {
    let mut ok = true;
    for n in names {
        let fits = match patterns {
            true => tool_pattern(n.str()),
            false => !n.str().contains('*'),
        };
        if !fits {
            let (why, label) = match patterns {
                true => (
                    format!("{key} name {:?} may hold one `*`, at its end", n.str()),
                    "a `*` before the end",
                ),
                false => (
                    format!(
                        "`{key}` names tools one by one, and {:?} is a pattern",
                        n.str()
                    ),
                    "a pattern in a pass list",
                ),
            };
            c.error("value.form", Some(n.span), why).label(label);
            ok = false;
        }
    }
    ok
}
