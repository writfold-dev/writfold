//! The words of the view: an edge's evidence class (law P), what its
//! reference resolved to, and how a root was read. Each maps an existing
//! word to the view's and decides nothing. Tested.
use writfold_core::compose::RefFact;
use writfold_core::gate::Standing;

/// Where an edge's evidence comes from (law P): an authored declaration,
/// an observation on the record, or a record of a class that stands.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Class {
    Declaration,
    Observation,
    Checked,
    Attested,
    Waived,
}

impl Class {
    pub fn word(self) -> &'static str {
        match self {
            Class::Declaration => "declaration",
            Class::Observation => "observation",
            Class::Checked => "checked",
            Class::Attested => "attested",
            Class::Waived => "waived",
        }
    }

    /// The class a standing stands on: its own, never another.
    pub fn of(standing: Standing) -> Class {
        match standing {
            Standing::Checked(_) => Class::Checked,
            Standing::Attested => Class::Attested,
            Standing::Waived => Class::Waived,
        }
    }
}

/// What an edge's reference resolved to.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Target {
    Resolved,
    Unresolved,
    Ambiguous,
}

impl Target {
    pub fn word(self) -> &'static str {
        match self {
            Target::Resolved => "resolved",
            Target::Unresolved => "unresolved",
            Target::Ambiguous => "ambiguous",
        }
    }

    /// What a closure reference's fact (`agent inspect`'s) says.
    pub fn of(fact: RefFact) -> Target {
        match fact {
            RefFact::Found => Target::Resolved,
            RefFact::Twice => Target::Ambiguous,
            RefFact::Missing | RefFact::WrongKind => Target::Unresolved,
        }
    }

    /// From how many definitions matched.
    pub fn count(n: usize) -> Target {
        match n {
            0 => Target::Unresolved,
            1 => Target::Resolved,
            _ => Target::Ambiguous,
        }
    }
}

/// How a root was read: a definition root, the run, the subject.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Read {
    Read,
    Unread,
    Missing,
}

impl Read {
    pub fn word(self) -> &'static str {
        match self {
            Read::Read => "read",
            Read::Unread => "unread",
            Read::Missing => "missing",
        }
    }
}
