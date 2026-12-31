//! The session's one authority (#1350): what the files and the mode say, as
//! Core's statements, and what each thing a call reaches for is under them.
//! A file's word is that file's statement; what a session approval covers
//! is an answer, said while it is in force ([`super::judge`]).
use super::{Engine, Tree};
use crate::id::AgentId;
use crate::profile::{ALL_ACTS, act_label};
use crate::standings::{DECLARED, Reach, Standings, done, reach_of};
use crate::tool::claim::Judge;
use crate::tool::{Allowed, Call, Dropped, Kept};
use crate::wants::{At, Want};
use writfold_core::guard::Decision;
use writfold_core::native::approval::Mode;
use writfold_core::native::approval::Standing;
use writfold_core::native::authority::{self, Act, By, Effect, Said};
use writfold_core::native::fleet;

/// What a dispatched call does as it starts (#1429): start with its
/// permit, ask the operator again, or refuse with why.
#[derive(Debug)]
pub(crate) enum AtStart {
    Start(Allowed),
    Ask,
    Refuse(String),
}

fn effect(reach: Reach) -> Effect {
    let (act, at) = done(reach);
    Effect {
        act,
        at,
        name: Vec::new(),
        call: 0,
    }
}

impl Standings {
    /// Whether some command may run in the sandbox in `mode`: only in open
    /// can every one run free, and there the authority says whether anything
    /// keeps one in.
    pub fn may_contain(&self, mode: Mode) -> bool {
        if mode != Mode::Open || !self.never_outside.is_empty() {
            return true;
        }
        let mut said = vec![authority::reserved()];
        said.extend(self.statements());
        said.extend(authority::mode(mode));
        let free = effect(Reach::Outside);
        let permitted = authority::permit(&said, &[], &[free], true, true);
        !permitted.dropped.is_empty()
    }
}

impl Engine {
    /// Whether an agent may write now: granted, and in the shared tree
    /// only while it holds that tree's write (`fleet::writes`).
    pub fn may_write(&self, agent: AgentId) -> bool {
        self.agents.get(&agent).is_some_and(|state| {
            fleet::writes(
                state.holds(Act::Write),
                state.tree != Tree::Shared,
                self.writer == Some(agent),
            )
        })
    }

    /// [`Standings::may_contain`] as the session stands.
    pub fn may_contain(&self) -> bool {
        self.standings.may_contain(self.mode())
    }

    /// Everything said about what the session may do.
    pub(super) fn authority(&self) -> Vec<Said> {
        self.authority_in(self.mode())
    }

    pub(super) fn authority_in(&self, mode: Mode) -> Vec<Said> {
        let mut all = vec![authority::reserved()];
        all.extend(self.standings.statements());
        all.extend(authority::mode(mode));
        all
    }

    /// Everything said about what `agent` may do: a right a child was not
    /// given is asked for, that call only, when its `askable` names that
    /// right, and is refused otherwise and in open. A right lent out to a
    /// live child (`Plan` or shared-tree `Write`) is refused without asking.
    /// The mode is read once, since the kernel's laws are over one mode's
    /// statements.
    pub(super) fn authority_of(&self, agent: AgentId) -> Vec<Said> {
        let mode = self.mode();
        let mut all = self.authority_in(mode);
        let Some(state) = self.agents.get(&agent) else {
            return all;
        };
        let lacks: Vec<Act> = (self.lacks(agent).into_iter())
            .map(|(act, _)| act)
            .collect();
        // A lent-out right (shared write or plan) cannot be borrowed back
        // while a child holds it; only a child's own ungranted rights may be
        // asked for by act (#1353, #1431).
        let askable: Vec<Act> = if state.parent.is_some() {
            (lacks.iter().copied())
                .filter(|act| {
                    let lent_write = *act == Act::Write && state.holds(Act::Write);
                    let lent_plan = *act == Act::Plan && state.life.lent_plan;
                    !lent_write && !lent_plan && self.named(agent, *act)
                })
                .collect()
        } else {
            Vec::new()
        };
        all.extend(authority::attenuate(&lacks, &askable, mode));
        all
    }

    /// What `agent` does not hold, in the acts and in words: for a child,
    /// every ungranted act (and shared write if lent); for the root, only
    /// rights currently lent to a live child.
    pub(super) fn lacks(&self, agent: AgentId) -> Vec<(Act, &'static str)> {
        let Some(state) = self.agents.get(&agent) else {
            return Vec::new();
        };
        ALL_ACTS
            .into_iter()
            .filter(|act| match act {
                Act::Write => !self.may_write(agent),
                other => !state.holds(*other),
            })
            .map(|act| (act, act_label(act).1))
            .collect()
    }

    /// `reach` as a file's `no`, naming the file.
    fn off(&self, reach: Reach) -> Option<Kept> {
        let by = self.standings.turned_off_by(reach)?;
        Some(Kept::Off {
            what: reach.words(),
            by,
        })
    }

    /// Why a command of `call` may not run with no sandbox, if something
    /// keeps it: the project's `never`, or a `no` about anything a free run
    /// could do (#1371).
    pub(super) fn kept_in(&self, call: &Call) -> Option<Kept> {
        if let Some(command) = self.standings.forbidden_outside(&call.subject) {
            return Some(Kept::Never(command));
        }
        // The free run is what the call would use: a `no` over it, or over
        // anything it could do, drops it.
        let free = Effect {
            call: call.id.0,
            ..effect(Reach::Outside)
        };
        let said = self.said_of(call);
        let permitted = authority::permit(&said, &[], &[free], true, true);
        permitted.dropped.first()?;
        if let Some(off) = self.off(Reach::Outside) {
            return Some(off);
        }
        let lacking = || self.lacks(call.agent).first().map(|(_, what)| *what);
        let off = self.off_elsewhere().and_then(|reach| self.off(reach));
        Some(off.unwrap_or_else(|| Kept::Lacks(lacking().unwrap_or("every right"))))
    }

    /// The reach a file turns off that a command with no sandbox could do
    /// anyway, if any (#1371). Fetching a page is not one.
    pub(super) fn off_elsewhere(&self) -> Option<Reach> {
        DECLARED.into_iter().find(|reach| {
            !matches!(reach, Reach::Web | Reach::Outside)
                && self.standings.declared(*reach) == Standing::Off
        })
    }

    /// What the call at `pos` of `agent` holds as everything stands now:
    /// what `permit` returns for what its tool declared.
    pub(super) fn allowed_at(&self, agent: AgentId, pos: usize) -> Allowed {
        let held = self
            .agents
            .get(&agent)
            .and_then(|state| state.calls.get(pos));
        match held {
            Some(held) => self.allowed_for(&held.call, held.answered),
            None => self.nothing(agent),
        }
    }

    fn nothing(&self, agent: AgentId) -> Allowed {
        Allowed {
            held: Vec::new(),
            dropped: Vec::new(),
            may_write: self.may_write(agent),
            answered: false,
            open: self.mode() == Mode::Open,
            unasked: Vec::new(),
            judge: Judge::default(),
        }
    }

    pub(super) fn allowed_for(&self, call: &Call, answered: bool) -> Allowed {
        let mut allowed = Allowed {
            answered,
            judge: Judge {
                said: self.said_of(call),
                present: !self.no_operator,
                declared: Vec::new(),
                names: self.names.clone(),
                again: match self.record(call).and_then(|held| held.again.as_ref()) {
                    Some(said) => match said.by() {
                        By::Answer(approval) => Some(approval),
                        By::Reserved
                        | By::NoOperator
                        | By::Parent
                        | By::Rule(_)
                        | By::OwnFile
                        | By::Project
                        | By::Mode(_)
                        | By::Nobody => None,
                    },
                    None => None,
                },
            },
            ..self.nothing(call.agent)
        };
        // A call whose effects were not read holds none.
        let Ok(wants) = self.wants(call) else {
            return allowed;
        };
        allowed.judge.declared = [wants.must.clone(), wants.would.clone()].concat();
        let (musts, permitted) = self.permitted(call, &wants);
        for named in &permitted.held {
            let list = if named.would { &wants.would } else { &musts };
            let Some(want) = list.get(named.at) else {
                continue;
            };
            if let (By::Mode(mode), Some(reach)) = (named.by, reach_of(want).map(Reach::name))
                && !allowed.unasked.contains(&(mode, reach))
            {
                allowed.unasked.push((mode, reach));
            }
            allowed.held.push(want.clone());
        }
        // Only open has a free run to lose.
        for named in permitted.dropped.iter().filter(|_| allowed.open) {
            if let Some(want) = wants.would.get(named.at) {
                let why = self.why_kept(call, named.by);
                let want = want.clone();
                allowed.dropped.push(Dropped { want, why });
            }
        }
        let kept_in = |one: &Dropped| (one.want.act, one.want.at) == (Act::Run, At::Guarded);
        if allowed.open && allowed.dropped.iter().any(kept_in) {
            self.spare(call, &mut allowed);
        }
        allowed
    }

    /// The words for a `no` that took what a call would also use.
    fn why_kept(&self, call: &Call, by: By) -> Kept {
        if by == By::Parent {
            let lacking = self.lacks(call.agent).first().map(|(_, what)| *what);
            return Kept::Lacks(lacking.unwrap_or("every right"));
        }
        self.kept_in(call).unwrap_or(Kept::Lacks("every right"))
    }

    /// What a dispatched call holds as it starts: it is judged again in the
    /// mode it starts in, by the approvals in force then. One that now needs
    /// the operator's answer asks instead of refusing (#1429); one that is
    /// refused does not start.
    pub(crate) fn at_start(&self, call: &Call) -> AtStart {
        let Some(held) = self.record(call) else {
            return AtStart::Refuse("not run: the call is no longer held".into());
        };
        let wants = match self.wants(call) {
            Ok(wants) => wants,
            Err(why) => return AtStart::Refuse(why),
        };
        if let Some(reason) = super::bound::outside_reason(self, call, &self.musts(call, &wants)) {
            return AtStart::Refuse(format!("not run: {reason}"));
        }
        let (musts, permitted) = self.permitted(call, &wants);
        match permitted.word {
            Decision::Pass => AtStart::Start(self.allowed_for(call, held.answered)),
            Decision::Ask => AtStart::Ask,
            Decision::Deny => AtStart::Refuse(self.start_refusal(call, &musts, &permitted)),
        }
    }

    /// A command kept in the sandbox in open also gets what nothing turns
    /// off: the work tree and the network, decided as what it would use.
    fn spare(&self, call: &Call, allowed: &mut Allowed) {
        let more = [
            Want::new(Act::Write, At::Tree, Vec::new()),
            Want::new(Act::Reach, At::Beyond, Vec::new()),
        ];
        let would: Vec<Effect> = (more.iter())
            .map(|want| want.effect(&self.names, call.id.0))
            .collect();
        let permitted = authority::permit(&self.said_of(call), &[], &would, true, true);
        for named in &permitted.held {
            if let Some(want) = more.get(named.at)
                && !allowed.holds(want.act, want.at)
            {
                allowed.held.push(want.clone());
            }
        }
    }

    /// How `reach` stands now.
    pub(super) fn stands(&self, reach: Reach) -> Standing {
        let decided = authority::decide(&self.authority(), &effect(reach), true, true);
        match decided.word {
            Decision::Pass => Standing::Held,
            Decision::Ask => Standing::Ask,
            Decision::Deny => Standing::Off,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::standings::{Standings, Words};
    use writfold_core::native::approval::{self, Mode};

    /// On every mode, reach and word of a file the one authority says what
    /// the standing kernel said.
    #[test]
    fn the_authority_says_what_the_standing_said() {
        for mode in [Mode::Confirm, Mode::Auto, Mode::Flow, Mode::Open] {
            for reach in DECLARED {
                for word in [Standing::Held, Standing::Ask, Standing::Off] {
                    let all = DECLARED.map(|reach| (reach, word));
                    let standings = Standings::default().says(&all);
                    let mut engine = Engine::new().0.with_standings(standings);
                    engine.mode = Some(mode);
                    let was = approval::standing(mode, reach.class(), Some(word));
                    assert_eq!(engine.stands(reach), was, "{mode:?} {reach:?} {word:?}");
                    // Reading the tree is held whatever a file says.
                    assert_eq!(engine.stands(Reach::Observe), Standing::Held);
                }
            }
        }
    }

    /// What no file says is no statement: the mode answers, as the standing
    /// kernel did with the built-in word, but that flow holds a commit.
    #[test]
    fn a_built_in_standing_is_no_statement() {
        let silent = Standings {
            operator: Words::default(),
            ..Standings::default()
        };
        assert!(silent.statements().is_empty());
        for mode in [Mode::Confirm, Mode::Auto, Mode::Flow, Mode::Open] {
            let mut engine = Engine::new().0.with_standings(silent.clone());
            engine.mode = Some(mode);
            for reach in DECLARED {
                let mut was = approval::standing(mode, reach.class(), None);
                if mode == Mode::Flow && reach == Reach::Commit {
                    was = Standing::Held;
                }
                assert_eq!(engine.stands(reach), was, "{mode:?} {reach:?}");
            }
        }
    }

    /// One reach turned off and the rest at their defaults: only a command
    /// outside the sandbox changes with it, and not for a web page (#1371).
    #[test]
    fn a_no_on_one_reach_bars_the_free_run_and_nothing_else() {
        let cases = DECLARED.map(|reach| {
            let off = Standings::default().says(&[(reach, Standing::Off)]);
            (reach, off)
        });
        for mode in [Mode::Confirm, Mode::Auto, Mode::Flow, Mode::Open] {
            for (turned, standings) in &cases {
                let mut engine = Engine::new().0.with_standings(standings.clone());
                engine.mode = Some(mode);
                for reach in DECLARED {
                    let word = Some(standings.declared(reach));
                    let mut was = approval::standing(mode, reach.class(), word);
                    if reach == Reach::Outside && *turned != Reach::Web {
                        was = Standing::Off;
                    }
                    assert_eq!(engine.stands(reach), was, "{mode:?} {turned:?} {reach:?}");
                }
            }
        }
    }
}
