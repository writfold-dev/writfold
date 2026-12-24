//! The session's one authority (#1350): what the files and the mode say, as
//! Core's statements, and what each thing a call reaches for is under them.
//! The first step of the wiring: the files' words are the merged standings,
//! and session answers are still read where they were.
use super::Engine;
use crate::id::AgentId;
use crate::standings::{DECLARED, Reach, done};
use crate::tool::{Allowed, Call, Dropped, Kept};
use crate::wants::{At, Want};
use writfold_core::guard::Decision;
use writfold_core::native::approval::Mode;
use writfold_core::native::approval::Standing;
use writfold_core::native::authority::{self, Act, Effect, Said};
use writfold_core::native::grants;

fn effect(reach: Reach) -> Effect {
    let (act, at) = done(reach);
    Effect {
        act,
        at,
        name: Vec::new(),
        call: 0,
    }
}

impl Engine {
    /// Everything said about what the session may do.
    pub(super) fn authority(&self) -> Vec<Said> {
        let mut all = vec![authority::reserved()];
        all.extend(self.standings.statements());
        all.extend(authority::mode(self.mode()));
        all
    }

    /// Everything said about what `agent` may do: a child's missing grants
    /// are a `no` each.
    fn authority_of(&self, agent: AgentId) -> Vec<Said> {
        let mut all = self.authority();
        let lacks: Vec<Act> = (self.lacks(agent).into_iter())
            .map(|(act, _)| act)
            .collect();
        all.extend(authority::attenuate(&lacks));
        all
    }

    /// What a child was not given, in the acts and in words; nothing for
    /// the session's own agent.
    fn lacks(&self, agent: AgentId) -> Vec<(Act, &'static str)> {
        let Some(state) = self.agents.get(&agent).filter(|one| one.parent.is_some()) else {
            return Vec::new();
        };
        let held = state.grants;
        let all = [
            (held.read, Act::Read, "read"),
            (self.may_write(agent), Act::Write, "write"),
            (held.network, Act::Reach, "the network"),
            (held.network, Act::Fetch, "the network"),
            (held.commit, Act::Commit, "commit"),
            (held.publish, Act::Publish, "publish"),
            (held.publish, Act::Push, "publish"),
            (held.deliver, Act::Deliver, "deliver"),
            (held.gate, Act::Gate, "gates"),
            (held.plan, Act::Plan, "the plan"),
        ];
        (all.into_iter())
            .filter(|(has, ..)| !has)
            .map(|(_, act, words)| (act, words))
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
        let said = self.authority_of(call.agent);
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

    /// What the call at `pos` of `agent` holds: what its tool said it does,
    /// which passed judgement, and what it would also use if that is held.
    pub(super) fn allowed_at(&self, agent: AgentId, pos: usize) -> Allowed {
        let held = self
            .agents
            .get(&agent)
            .and_then(|state| state.calls.get(pos));
        let judged_open = held.is_some_and(|held| held.open);
        let mut allowed = Allowed {
            held: Vec::new(),
            dropped: Vec::new(),
            agent: self.held_for(agent, grants::Effect::Write),
            answered: held.is_some_and(|held| held.answered),
            open: judged_open && self.mode() == Mode::Open,
        };
        // A call whose effects were not read holds none.
        let Some((held, Some(Ok(wants)))) = held.map(|held| (held, &held.wants)) else {
            return allowed;
        };
        allowed.held.clone_from(&wants.must);
        // Outside open nothing holds a free run but the call's own asking.
        if judged_open {
            for want in &wants.would {
                self.use_too(&held.call, want, &mut allowed);
            }
            if allowed.open && !allowed.dropped.is_empty() {
                self.spare(&mut allowed);
            }
        }
        allowed
    }

    /// Hold `want`, which the call would also use, if the authority holds it
    /// now; say who took it if a `no` did.
    fn use_too(&self, call: &Call, want: &Want, allowed: &mut Allowed) {
        let want = want.clone();
        if !allowed.open {
            let why = Kept::LeftOpen;
            allowed.dropped.push(Dropped { want, why });
        } else if let Some(why) = self.kept_in(call) {
            allowed.dropped.push(Dropped { want, why });
        } else {
            allowed.held.push(want);
        }
    }

    /// What a dispatched call holds as it starts: the permit is asked again,
    /// for the operator may have left open while it waited. An explicit run
    /// outside the sandbox that only open let pass does not start.
    pub(crate) fn at_start(&self, call: &Call, dispatched: &Allowed) -> Result<Allowed, String> {
        let pos = self.agents.get(&call.agent).and_then(|state| {
            let same = |held: &super::Held| held.call.id == call.id;
            state.calls.iter().position(same)
        });
        let held = pos.and_then(|pos| self.agents.get(&call.agent)?.calls.get(pos));
        // Only the mark of open can go stale; an adopted call has none.
        let Some((pos, held)) = pos.zip(held).filter(|(_, held)| held.open) else {
            return Ok(dispatched.clone());
        };
        let now = self.allowed_at(call.agent, pos);
        let outside = now.free() && !now.open && !held.answered;
        if outside && self.stands(Reach::Outside) != Standing::Held {
            return Err("not run: you left open before it started; ask again".into());
        }
        Ok(now)
    }

    /// A command kept in the sandbox in open gets what nothing turns off:
    /// the work tree and the network.
    fn spare(&self, allowed: &mut Allowed) {
        let kept = |reach| self.standings.declared(reach) == Standing::Off;
        let all = [
            (
                allowed.agent.write && !kept(Reach::Change),
                Act::Write,
                At::Tree,
            ),
            (
                allowed.agent.network && !kept(Reach::Network),
                Act::Reach,
                At::Beyond,
            ),
        ];
        for (has, act, at) in all {
            if has && !allowed.holds(act, at) {
                allowed.held.push(Want::new(act, at, Vec::new()));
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
