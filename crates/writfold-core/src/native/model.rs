//! Which model, and at what effort, a child runs on (#974,
//! `proofs/Calculus/Model.lean`, `docs/rfcs/2026-12-22-child-models.md`).
//! Nothing here is wired yet. The host reads the operator's and the
//! project's lists, gives every model name a number, and says which efforts
//! each model takes; these kernels decide.
//!
//! Three sources may name a child's model and effort, the most specific
//! first: the `spawn` call, the child's profile and the session. A name or
//! an effort is used only where the operator's list allows it. The
//! session's own model is always allowed.
//!
//! Laws (each a theorem in `Calculus.Model`, linked by `*_implements`):
//! - `never_outside_allowed`: the model used is the session's or is listed.
//! - `effort_within`: the effort sent is one its model's row allows, or is
//!   the session's on the session's model.
//! - `project_never_widens`: narrowing by a project's list gives no model
//!   and no effort the operator's list did not.
//! - `spawn_over_profile_over_session`: the most specific name wins and
//!   `source` says whose it was.
//! - `inherit_when_unnamed`: with nothing named, the session's choice.
//! - `spawn_outside_refused`: a `spawn` name outside the set is refused,
//!   never replaced.
//! - `profile_outside_falls_back`: a profile name outside the set gives the
//!   session's choice and says so; `strict_refuses_a_profile` when strict.
//! - `child_never_widens`: what a grandchild is given, its parent could
//!   have been given.
//! - `refusal_names_the_set`: a refusal carries exactly the allowed names.
use alloc::vec::Vec;

mod efforts;
pub use efforts::{Effort, Efforts, Sent, Stated, both, least, open, takes};

/// One model of a list: its number and what it may be asked for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Row {
    pub model: u64,
    pub efforts: Efforts,
}

/// What a `spawn` call or a profile asks for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Request {
    pub model: Option<u64>,
    pub effort: Option<Stated>,
}

/// The main agent's choice, and what its model takes where no list says.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Session {
    pub model: u64,
    pub effort: Stated,
    pub takes: Efforts,
}

/// Who named the model.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Source {
    Spawn,
    Profile,
    Session,
}

/// What a refusal is about.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Unallowed {
    SpawnModel,
    SpawnEffort,
    /// Only when the operator's list is strict.
    ProfileModel,
    /// Only when the operator's list is strict.
    ProfileEffort,
}

/// What a child runs on, or why it does not start.
#[derive(Debug, Eq, PartialEq)]
pub enum Chosen {
    Use {
        model: u64,
        effort: Sent,
        source: Source,
        /// The profile's model is not allowed: the session's was used.
        dropped_model: bool,
        /// The profile's effort is not allowed: it was not used.
        dropped_effort: bool,
    },
    Refused {
        why: Unallowed,
        /// What the session's model may be asked for.
        session: Efforts,
        /// The other allowed models.
        others: Vec<Row>,
    },
}

/// The model half of the decision.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Model {
    Use {
        model: u64,
        efforts: Efforts,
        source: Source,
        dropped: bool,
    },
    Refused(Unallowed),
}

/// What the first row of `model` allows.
pub fn row(rows: &[Row], model: u64) -> Option<Efforts> {
    let mut index = 0;
    while index < rows.len() {
        if rows[index].model == model {
            return Some(rows[index].efforts);
        }
        index += 1;
    }
    None
}

/// The operator's list met with a project's, which can only remove: a
/// model the project leaves out is gone, and one it names keeps what both
/// allow. The session's model `keep` is never removed, so its cap is not
/// lifted by leaving it out. A project that has no list changes nothing.
pub fn narrow(operator: &[Row], project: Option<&[Row]>, keep: u64) -> Vec<Row> {
    let mut left = Vec::new();
    let mut index = 0;
    while index < operator.len() {
        let mine = operator[index];
        if let Some(efforts) = kept(mine, project, keep) {
            left.push(Row {
                model: mine.model,
                efforts,
            });
        }
        index += 1;
    }
    left
}

/// What one of the operator's rows allows after the project's list.
pub fn kept(mine: Row, project: Option<&[Row]>, keep: u64) -> Option<Efforts> {
    let Some(theirs) = project else {
        return Some(mine.efforts);
    };
    match row(theirs, mine.model) {
        Some(efforts) => Some(both(mine.efforts, efforts)),
        None => {
            if mine.model == keep {
                Some(mine.efforts)
            } else {
                None
            }
        }
    }
}

/// What the session's model may be asked for: its row's cap, else what it
/// takes.
pub fn own(session: Session, allowed: &[Row]) -> Efforts {
    match row(allowed, session.model) {
        Some(efforts) => efforts,
        None => session.takes,
    }
}

/// What `model` may be asked for, or `None` when a child may not have it.
pub fn usable(session: Session, allowed: &[Row], model: u64) -> Option<Efforts> {
    if model == session.model {
        return Some(own(session, allowed));
    }
    match row(allowed, model) {
        Some(efforts) => {
            if open(efforts) {
                Some(efforts)
            } else {
                None
            }
        }
        None => None,
    }
}

/// The allowed models other than the session's, in the list's order.
pub fn others(session: Session, allowed: &[Row]) -> Vec<Row> {
    let mut names = Vec::new();
    let mut index = 0;
    while index < allowed.len() {
        let model = allowed[index].model;
        if model != session.model
            && let Some(efforts) = usable(session, allowed, model)
        {
            names.push(Row { model, efforts });
        }
        index += 1;
    }
    names
}

/// The model: the `spawn` call's, else the profile's, else the session's.
/// A `spawn` name that is not allowed is refused; a profile's gives the
/// session's model, or is refused when `strict`.
pub fn model(
    spawn: Option<u64>,
    profile: Option<u64>,
    session: Session,
    allowed: &[Row],
    strict: bool,
) -> Model {
    if let Some(named) = spawn {
        return match usable(session, allowed, named) {
            Some(efforts) => Model::Use {
                model: named,
                efforts,
                source: Source::Spawn,
                dropped: false,
            },
            None => Model::Refused(Unallowed::SpawnModel),
        };
    }
    let mut dropped = false;
    if let Some(named) = profile {
        match usable(session, allowed, named) {
            Some(efforts) => {
                return Model::Use {
                    model: named,
                    efforts,
                    source: Source::Profile,
                    dropped: false,
                };
            }
            None => {
                if strict {
                    return Model::Refused(Unallowed::ProfileModel);
                }
                dropped = true;
            }
        }
    }
    Model::Use {
        model: session.model,
        efforts: own(session, allowed),
        source: Source::Session,
        dropped,
    }
}

/// The effort of `model` when nobody names one: the session's where the
/// model is the session's or allows it, else none stated where that is
/// allowed, else the least the row names.
pub fn inherited(session: Session, model: u64, efforts: Efforts) -> Sent {
    if model == session.model || takes(efforts, session.effort) {
        Sent::Session
    } else if efforts.unset {
        Sent::Unset
    } else {
        least(efforts)
    }
}

/// The profile's effort, where it applies to `model`: a profile that names
/// a model states its effort for that model and no other.
pub fn profiles(profile: Request, model: u64) -> Option<Stated> {
    match profile.model {
        Some(named) => {
            if named == model {
                profile.effort
            } else {
                None
            }
        }
        None => profile.effort,
    }
}

/// A stated effort as the one to send.
pub fn sent(stated: Stated) -> Sent {
    match stated {
        Stated::Word(effort) => Sent::Word(effort),
        Stated::Unset | Stated::Other => Sent::Unset,
    }
}

/// A refusal, with every allowed name.
pub fn refused(why: Unallowed, session: Session, allowed: &[Row]) -> Chosen {
    Chosen::Refused {
        why,
        session: own(session, allowed),
        others: others(session, allowed),
    }
}

/// What a child runs on. `allowed` is the operator's list as [`narrow`]
/// left it.
pub fn choose(
    spawn: Request,
    profile: Request,
    session: Session,
    allowed: &[Row],
    strict: bool,
) -> Chosen {
    match model(spawn.model, profile.model, session, allowed, strict) {
        Model::Refused(why) => refused(why, session, allowed),
        Model::Use {
            model,
            efforts,
            source,
            dropped,
        } => {
            let mut lost = false;
            let effort = match spawn.effort {
                Some(stated) => {
                    if !takes(efforts, stated) {
                        return refused(Unallowed::SpawnEffort, session, allowed);
                    }
                    sent(stated)
                }
                None => match profiles(profile, model) {
                    Some(stated) => {
                        if takes(efforts, stated) {
                            sent(stated)
                        } else {
                            if strict {
                                return refused(Unallowed::ProfileEffort, session, allowed);
                            }
                            lost = true;
                            inherited(session, model, efforts)
                        }
                    }
                    None => inherited(session, model, efforts),
                },
            };
            Chosen::Use {
                model,
                effort,
                source,
                dropped_model: dropped,
                dropped_effort: lost,
            }
        }
    }
}

#[cfg(test)]
mod tests;
