//! The session's one authority (#1350): what the files and the mode say, as
//! Core's statements, and what each thing a call reaches for is under them.
//! The first step of the wiring: the files' words are the merged standings,
//! and session answers are still read where they were.
use super::Engine;
use crate::id::AgentId;
use crate::standings::Reach;
use crate::tool::{Call, Kept, Open};
use writfold_core::guard::Decision;
use writfold_core::native::approval::Standing;
use writfold_core::native::authority::{self, Act, At, Effect, Far, Name, Said, Scope, Word};

/// Every reach a harness file gives a word to.
const DECLARED: [Reach; 8] = [
    Reach::Change,
    Reach::Network,
    Reach::Folders,
    Reach::Outside,
    Reach::Deliver,
    Reach::Publish,
    Reach::Commit,
    Reach::Web,
];

/// What a reach does, and to what.
fn done(reach: Reach) -> (Act, At) {
    match reach {
        Reach::Observe => (Act::Read, At::Tree),
        Reach::Change => (Act::Write, At::Tree),
        Reach::Network => (Act::Reach, At::Beyond),
        Reach::Web => (Act::Fetch, At::Beyond),
        Reach::Folders => (Act::Read, At::Beyond),
        Reach::Outside => (Act::Run, At::Guarded),
        Reach::Deliver => (Act::Deliver, At::Tree),
        Reach::Publish => (Act::Publish, At::Tree),
        Reach::Commit => (Act::Commit, At::Tree),
    }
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

/// A file's word about everything one reach does: a `no` from where the
/// reach lies outwards, so that a word about folders says nothing of reading
/// the tree. A word about publishing is one about pushing too.
fn said(reach: Reach, standing: Standing) -> Vec<Said> {
    let (act, at) = done(reach);
    let word = match standing {
        Standing::Held => Word::Hold,
        Standing::Ask => Word::Ask,
        Standing::Off => Word::No,
    };
    let mut acts = vec![act];
    if act == Act::Publish {
        acts.push(Act::Push);
    }
    // A folder beyond the tree is read and written.
    if reach == Reach::Folders {
        acts.push(Act::Write);
    }
    let one = |act| {
        let lo = authority::far(act, at);
        // Only a `no` reaches outward: a hold or a question is about the
        // reach's own rung, so that `change` says nothing of what lies
        // beyond the tree.
        let hi = match word {
            Word::No => Far::Reserved,
            Word::Ask | Word::Hold => lo,
        };
        let scope = Scope {
            act: Some(act),
            lo,
            hi,
            name: Name::Any,
            call: None,
        };
        authority::own_file(word, scope)
    };
    acts.into_iter().map(one).collect()
}

impl Engine {
    /// Everything said about what the session may do.
    pub(super) fn authority(&self) -> Vec<Said> {
        let mut all = vec![authority::reserved()];
        let files = DECLARED.into_iter();
        all.extend(files.flat_map(|reach| said(reach, self.standings.declared(reach))));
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
        all.extend(authority::attenuate(&lacks, &[], self.mode()));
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

    /// Why a command of `call` may not run with no sandbox, if something
    /// keeps it: the project's `never`, or a `no` about anything a free run
    /// could do (#1371).
    pub(super) fn kept_in(&self, call: &Call) -> Option<Kept> {
        if self.standings.forbidden_outside(&call.subject).is_some() {
            return Some(Kept::Never);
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
        if self.standings.declared(Reach::Outside) == Standing::Off {
            return Some(Kept::Off(Reach::Outside.words()));
        }
        let off = self.off_elsewhere();
        let lacking = || self.lacks(call.agent).first().map(|(_, what)| *what);
        Some(match off {
            Some(reach) => Kept::Off(reach.words()),
            None => Kept::Lacks(lacking().unwrap_or("every right")),
        })
    }

    /// The reach a file turns off that a command with no sandbox could do
    /// anyway, if any (#1371). Fetching a page is not one.
    pub(super) fn off_elsewhere(&self) -> Option<Reach> {
        DECLARED.into_iter().find(|reach| {
            !matches!(reach, Reach::Web | Reach::Outside)
                && self.standings.declared(*reach) == Standing::Off
        })
    }

    /// How a command of `call`, judged in open, runs: with no sandbox when
    /// nothing keeps it in, else with what is not turned off.
    pub(super) fn open_run(&self, call: &Call) -> Open {
        let Some(why) = self.kept_in(call) else {
            return Open::Free;
        };
        let held = self.agents.get(&call.agent).map(|one| one.grants);
        let network = held.is_some_and(|held| held.network);
        let kept = |reach| self.standings.declared(reach) == Standing::Off;
        Open::Contained {
            write: self.may_write(call.agent) && !kept(Reach::Change),
            network: network && !kept(Reach::Network),
            why,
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
    use crate::standings::Standings;
    use writfold_core::native::approval::{self, Mode};

    /// On every mode, reach and word of a file the one authority says what
    /// the standing kernel said.
    #[test]
    fn the_authority_says_what_the_standing_said() {
        for mode in [Mode::Confirm, Mode::Auto, Mode::Flow, Mode::Open] {
            for reach in DECLARED {
                for word in [Standing::Held, Standing::Ask, Standing::Off] {
                    let standings = Standings {
                        change: word,
                        network: word,
                        folders: word,
                        outside: word,
                        deliver: word,
                        publish: word,
                        commit: word,
                        web: word,
                        ..Standings::default()
                    };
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

    /// One reach turned off and the rest at their defaults: only a command
    /// outside the sandbox changes with it, and not for a web page (#1371).
    #[test]
    fn a_no_on_one_reach_bars_the_free_run_and_nothing_else() {
        let off = Standing::Off;
        let defaults = Standings::default;
        let cases = [
            (
                Reach::Outside,
                Standings {
                    outside: off,
                    ..defaults()
                },
            ),
            (
                Reach::Change,
                Standings {
                    change: off,
                    ..defaults()
                },
            ),
            (
                Reach::Network,
                Standings {
                    network: off,
                    ..defaults()
                },
            ),
            (
                Reach::Folders,
                Standings {
                    folders: off,
                    ..defaults()
                },
            ),
            (
                Reach::Deliver,
                Standings {
                    deliver: off,
                    ..defaults()
                },
            ),
            (
                Reach::Publish,
                Standings {
                    publish: off,
                    ..defaults()
                },
            ),
            (
                Reach::Commit,
                Standings {
                    commit: off,
                    ..defaults()
                },
            ),
            (
                Reach::Web,
                Standings {
                    web: off,
                    ..defaults()
                },
            ),
        ];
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
