//! A call as it was asked for.
use super::{PlannedCommit, Shown};
use crate::tool::Kind;
use crate::wants::Wants;

/// One call a model or the host asked for, before the engine gave it an
/// identity. A host that only knows what to run makes a [`Named`], and the
/// driver asks its tool for the effects. Outside this crate a `Wanted` is
/// otherwise only read back from a record, with [`Wanted::recorded`].
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct Wanted {
    pub tool: String,
    pub kind: Kind,
    pub subject: String,
    pub args: String,
    /// The host found the call needs the network, which its tool's name
    /// and arguments do not say (a gate whose definition declares it).
    /// Journaled with the call, so a replay classifies it as the live
    /// session did without reading the definition again.
    pub net: bool,
    /// The folders the call asks for beyond the work tree, as the host
    /// resolved them when the call arrived (#981): links followed, and
    /// whether each holds a sign-in. Journaled with the call, as `net` is.
    /// Empty when it asks none, or when one cannot be resolved.
    pub shows: Vec<Shown>,
    /// What a `commit` call would make, as the host planned it (#853);
    /// journaled with the call. `None` for every other call.
    pub commit: Option<Box<PlannedCommit>>,
    /// The effects its tool said it has, or why it could not say (#1350);
    /// journaled with the call. `None` for a call the engine runs itself.
    pub wants: Option<Said>,
    /// Its arguments did not read (#1836): `args` is what came, `wants`
    /// why, and it is refused.
    pub unread: bool,
}

/// What a tool said of a call's effects.
pub type Said = Result<Box<Wants>, String>;

/// What a maker of a call knows of it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Named {
    pub tool: String,
    pub kind: Kind,
    pub subject: String,
    pub args: String,
}

/// What a record holds of a call beside what names it.
#[derive(Clone, Debug, Default)]
pub struct Recorded {
    pub net: bool,
    pub shows: Vec<Shown>,
    pub commit: Option<Box<PlannedCommit>>,
    pub wants: Option<Said>,
    pub unread: bool,
}

impl Wanted {
    /// A call read back from a record, as it was told then; nothing asks
    /// about it again.
    pub fn recorded(call: Named, recorded: Recorded) -> Self {
        let Recorded {
            net,
            shows,
            commit,
            wants,
            unread,
        } = recorded;
        Self {
            net,
            shows,
            commit,
            wants,
            tool: call.tool,
            kind: call.kind,
            subject: call.subject,
            args: call.args,
            unread,
        }
    }

    /// A `spawn`, which the engine runs itself and knows the effects of.
    pub fn spawn(subject: String, args: String) -> Self {
        Self::plain("spawn".to_owned(), Kind::Spawn, subject, args)
    }

    /// The call as `agent`'s tool is asked about its effects, before the
    /// engine gives it an identity.
    pub fn asked(&self, agent: crate::id::AgentId) -> crate::tool::Call {
        crate::tool::Call {
            id: crate::id::CallId(0),
            agent,
            tool: self.tool.clone(),
            kind: self.kind,
            subject: self.subject.clone(),
            args: self.args.clone(),
            net: self.net,
            shows: self.shows.clone(),
            commit: self.commit.clone(),
        }
    }

    /// A call the host found nothing about.
    pub(crate) fn plain(tool: String, kind: Kind, subject: String, args: String) -> Self {
        Self {
            net: false,
            shows: Vec::new(),
            commit: None,
            wants: None,
            unread: false,
            tool,
            kind,
            subject,
            args,
        }
    }
}
