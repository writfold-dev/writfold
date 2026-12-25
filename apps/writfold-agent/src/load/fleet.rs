//! The fleet's load test (#532): the engine alone, with 64 children, each
//! streaming. A root spawns 8 children and each of them spawns 7, every
//! site passing at once; then every agent streams text. What it measures
//! is this process's work in `Engine::step`: a lower bound, with no Core
//! policy and no model in it.
use std::time::Instant;
use writfold_harness::{
    engine::Engine,
    event::{Command, Event, View, Wanted},
    id::AgentId,
    site::{Site, Verdict},
    tool::Kind,
};

use super::report::{Spread, spread};

/// What one fleet run measured.
#[derive(Clone, Debug, Default)]
pub struct Fleet {
    pub children: u32,
    /// `subagent-start` passed to the child's first model request, the
    /// steps of the start and of its opening prompt: engine only.
    pub start_to_request: Spread,
    /// One `Engine::step` with every agent live and streaming, in
    /// nanoseconds; a tick every round is among them.
    pub step: Spread,
    /// Resident memory the fleet added, per child, transcript apart.
    pub bytes_per_child: u64,
}

/// What the fleet may cost (the subagents RFC's budgets): the engine's own
/// work, so these are a floor under the real ones.
pub const START_P99_MICROS: u128 = 200;
pub const STEP_P99_NANOS: u128 = 200_000;
pub const BYTES_PER_CHILD: u64 = 64 * 1024;

impl Fleet {
    /// Which budgets this run went over, in words; empty when none.
    pub fn over(&self) -> Vec<String> {
        let mut over = Vec::new();
        if self.start_to_request.p99 > START_P99_MICROS {
            over.push(format!(
                "subagent-start to first request p99 {} µs over {START_P99_MICROS} µs",
                self.start_to_request.p99
            ));
        }
        if self.step.p99 > STEP_P99_NANOS {
            over.push(format!(
                "Engine::step p99 {} ns over {STEP_P99_NANOS} ns",
                self.step.p99
            ));
        }
        if self.bytes_per_child > BYTES_PER_CHILD {
            over.push(format!(
                "{} bytes a child over {BYTES_PER_CHILD}",
                self.bytes_per_child
            ));
        }
        over
    }
}

fn rss() -> u64 {
    std::fs::read_to_string("/proc/self/statm")
        .ok()
        .and_then(|text| {
            text.split_whitespace()
                .nth(1)
                .and_then(|n| n.parse::<u64>().ok())
        })
        .map_or(0, |pages| pages.saturating_mul(4096))
}

fn micros(since: Instant) -> u128 {
    since.elapsed().as_micros()
}

struct Run {
    engine: Engine,
    steps: Vec<u128>,
}

impl Run {
    fn step(&mut self, event: Event) -> Vec<Command> {
        let at = Instant::now();
        let out = self.engine.step(event);
        self.steps.push(at.elapsed().as_nanos());
        out
    }

    /// Pass every wait the commands ask, and those that follow; the agents
    /// that were added, and how long each start to first request took.
    fn settle(&mut self, mut commands: Vec<Command>, starts: &mut Vec<u128>) -> Vec<AgentId> {
        let mut added = Vec::new();
        let mut waits = Vec::new();
        loop {
            for command in commands.drain(..) {
                match command {
                    Command::Consult {
                        agent,
                        site,
                        consult,
                        call,
                        ..
                    } => waits.push((agent, site, consult, call.map(|call| call.id))),
                    Command::Show(View::AgentAdded { agent, .. }) => added.push(agent),
                    _ => {}
                }
            }
            if waits.is_empty() {
                return added;
            }
            let (agent, site, consult, call) = waits.remove(0);
            let at = Instant::now();
            commands = self.step(Event::Verdict {
                agent,
                site,
                consult,
                call,
                verdict: Verdict::pass(),
            });
            if matches!(site, Site::SubagentStart | Site::PromptSubmit) && agent != AgentId::MAIN {
                starts.push(micros(at));
            }
        }
    }
}

fn spawns(count: u32, tag: &str) -> Vec<Wanted> {
    (0..count)
        .map(|n| Wanted {
            wants: None,
            net: false,
            shows: Vec::new(),
            commit: None,
            tool: "spawn".into(),
            kind: Kind::Spawn,
            subject: format!("{tag}{n}"),
            args: "review".into(),
        })
        .collect()
}

/// A root with 8 children of 7 each (fewer if `children` is smaller),
/// every one streaming for `rounds` rounds.
pub fn run(children: u32, rounds: u32) -> Fleet {
    let before = rss();
    let (engine, _) = Engine::with_limits(1_000_000, 10_000, 8);
    let mut fleet = Run {
        engine,
        steps: Vec::new(),
    };
    let mut starts = Vec::new();
    let first = fleet.step(Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".into(),
    });
    fleet.settle(first, &mut starts);
    let top = children.min(8);
    let asked = fleet.step(Event::ModelCalls {
        agent: AgentId::MAIN,
        calls: spawns(top, "a"),
    });
    let mut kids = fleet.settle(asked, &mut starts);
    let mut left = children.saturating_sub(top);
    for parent in kids.clone() {
        let take = left.min(7);
        if take == 0 {
            break;
        }
        left -= take;
        let asked = fleet.step(Event::ModelCalls {
            agent: parent,
            calls: spawns(take, "b"),
        });
        kids.extend(fleet.settle(asked, &mut starts));
    }
    let added = rss().saturating_sub(before);
    fleet.steps.clear();
    for round in 0..rounds {
        fleet.step(Event::Tick {
            now_ms: u64::from(round),
        });
        for agent in &kids {
            fleet.step(Event::ModelText {
                agent: *agent,
                text: format!("token {round} "),
            });
        }
    }
    Fleet {
        children: u32::try_from(kids.len()).unwrap_or(u32::MAX),
        start_to_request: spread(starts),
        step: spread(fleet.steps),
        bytes_per_child: added / u64::from(children.max(1)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fleet_of_sixty_four_children_starts_and_streams() {
        let got = run(64, 3);
        assert_eq!(got.children, 64);
        println!("{got:?}");
    }

    #[test]
    fn a_fleet_over_a_budget_says_which() {
        let mut got = Fleet::default();
        assert!(got.over().is_empty());
        got.step.p99 = STEP_P99_NANOS + 1;
        got.bytes_per_child = BYTES_PER_CHILD + 1;
        let over = got.over();
        assert_eq!(over.len(), 2, "{over:?}");
        assert!(over[0].starts_with("Engine::step") && over[1].contains("a child"));
    }
}
