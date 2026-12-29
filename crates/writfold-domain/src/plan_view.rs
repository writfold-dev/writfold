//! What a screen may say of a run's plan (#1654): the facts of
//! `kb plan status --gates`, typed, with no layout and no sentence of a
//! drawing. The KB builds it and the harness's screen draws it.

/// The plan of one run as read at one moment.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlanView {
    /// The run's id; empty when the session has none.
    pub run: String,
    pub shape: Shape,
    /// How the stored index stood when it was read.
    pub index: Index,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Shape {
    NoRun,
    /// The run has no plan; the templates that are defined, and the files
    /// of those that cannot be read.
    NoPlan {
        templates: Vec<Template>,
        unreadable: Vec<String>,
    },
    /// The records give no single list; why.
    Unreadable {
        why: String,
    },
    Plan(Box<Plan>),
}

/// The premises of a step are read from the KB's index, which a screen
/// never refreshes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Index {
    Current,
    /// This many files of the KB differ from what the index has; zero when
    /// the two cannot be compared.
    Behind(usize),
    /// Busy or being built: what needs it is not judged, and a second
    /// read may have it.
    Unread,
    /// There is none yet.
    Absent,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Template {
    pub name: String,
    pub description: String,
    pub steps: Vec<String>,
    /// Where it was read from, for the pager.
    pub source: String,
    /// The file itself, for the host to show.
    pub file: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Plan {
    /// The root templates the plan was set from, first first.
    pub templates: Vec<String>,
    /// The kernel's word: `incomplete`, `closed-incomplete`,
    /// `policy-moved`, `complete-stale`, `complete-with-exceptions` or
    /// `complete`.
    pub word: String,
    /// Whether gates were judged; false in the first frame and where the
    /// session has no subject repository.
    pub judged: bool,
    pub steps: Vec<Step>,
    pub counts: Counts,
    /// What `plan status` says beside its rows.
    pub notes: Vec<String>,
    /// Event files that count for nothing: (path, why).
    pub invalid: Vec<(String, String)>,
}

#[tauten::pure]
impl Plan {
    /// The current step's place in the whole list, from one, and the
    /// list's length; `None` when every step is closed.
    #[tauten::ensures(result.is_none_or(|(at, total)| at >= 1 && at <= total))]
    pub fn place(&self) -> Option<(usize, usize)> {
        let at = self.steps.iter().position(|s| s.how == How::Current)?;
        Some((at.saturating_add(1), self.steps.len()))
    }
}

#[derive(Clone, Copy, Default, Debug, Eq, PartialEq)]
pub struct Counts {
    pub passed: usize,
    pub attested: usize,
    pub waived: usize,
    pub skipped: usize,
    pub stale: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Step {
    /// `change#1/design`: the step's identity.
    pub path: String,
    /// Its own name.
    pub name: String,
    /// How many splices deep it lies, from zero.
    pub depth: u8,
    pub how: How,
    /// Done, and what it rested on no longer holds.
    pub stale: bool,
    /// The step's gates and deliveries, in the template's order.
    pub gates: Vec<Gate>,
    /// Premises of a done step that do not hold.
    pub premises: Vec<Premise>,
    /// Set on a step that repeats a body in rounds.
    pub rounds: Option<Rounds>,
    /// The round of an enclosing loop this step belongs to.
    pub round: Option<usize>,
    /// A step of an earlier round: history, not judged again.
    pub superseded: bool,
    /// `locked`, `template-moved`, `policy-moved`, `out-of-order`,
    /// `two-plans` or `repeated`.
    pub flags: Vec<String>,
    /// The plan's own next command, on the current step.
    pub next: Option<String>,
    /// The record that closed it, else the splice that added it.
    pub record: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum How {
    Later,
    Current,
    Done {
        closed: Closed,
        recorded: String,
    },
    Skipped {
        reason: String,
        by: String,
        recorded: String,
    },
}

/// How a done step was closed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Closed {
    Passed,
    Attested,
    Waived,
}

impl Closed {
    pub const fn word(self) -> &'static str {
        match self {
            Self::Passed => "passed",
            Self::Attested => "attested",
            Self::Waived => "waived",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum State {
    Open,
    Satisfied,
    Stale,
    Failed,
    Unknown,
    Attested,
    Waived,
    /// No usable definition.
    Undefined,
    /// Of a later step: named, never given a standing.
    Later,
    /// Not read yet.
    Judging,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Gate {
    pub id: String,
    pub state: State,
    /// Whether nothing more is owed: a standing the gate's `accept` leaves
    /// out owes still.
    pub met: bool,
    /// The receipt or statement that stands for it.
    pub evidence: Option<String>,
    /// The command's run, from a receipt.
    pub ran: Option<Ran>,
    /// How it stood when its step was closed.
    pub at_close: Option<Closed>,
    /// Required items covered, of a checklist.
    pub covered: Option<(usize, usize)>,
    /// What a delivery says of itself.
    pub delivery: Option<String>,
    /// A person's or an agent's statement closes it, not a command.
    pub said: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Ran {
    pub argv: Vec<String>,
    pub exit: Option<i64>,
    /// `exit`, `timeout`, `killed` and so on.
    pub ending: String,
    pub duration_ms: u64,
    pub recorded: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Premise {
    pub record: String,
    /// `moved`, `unresolved: missing` and so on.
    pub word: String,
    pub recorded: String,
    pub now: Option<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rounds {
    pub round: usize,
    pub max: usize,
    pub min: usize,
    /// No round is left.
    pub spent: bool,
}
