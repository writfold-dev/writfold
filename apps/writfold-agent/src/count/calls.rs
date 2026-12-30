//! The calls of one journal, each with what came of it.
//!
//! A `call` line has no id: the engine gives it one when it applies the
//! event. An `intent` line has the id beside the same agent, tool and
//! arguments, so a call that ran is matched by what it says. A call that
//! never ran has only its `released` line, and takes the first call of that
//! agent and kind that nothing else claimed. What is left on either side is
//! counted as unmatched.
use crate::journal::Line;
use crate::journal::Read;
use writfold_harness::{
    engine::report::Release,
    event::Event,
    id::{AgentId, CallId},
    tool::{Kind, Outcome, ResultClass},
};

/// One call a model asked for, or one the host made for an attached file.
pub struct Made<'a> {
    pub agent: AgentId,
    pub tool: &'a str,
    pub kind: Kind,
    pub args: &'a str,
    /// Which of the agent's requests asked for it, from 1; 0 where the
    /// journal shows none.
    pub request: usize,
    /// The row of the journal the call stands at.
    pub at: usize,
    pub id: Option<CallId>,
    pub release: Option<Release>,
    pub outcome: Option<&'a Outcome>,
    /// Closed result/refusal class recorded on the journal line (#1514).
    pub class: Option<ResultClass>,
    /// The rights a mode held without asking.
    pub held: &'a [String],
    /// The host's own call, not the model's.
    pub host: bool,
}

pub struct Matched<'a> {
    pub calls: Vec<Made<'a>>,
    /// `released` lines that no call line accounts for.
    pub strays: usize,
}

pub fn of(read: &Read) -> Matched<'_> {
    let mut calls = asked_for(read);
    intents(&mut calls, read);
    let strays = releases(&mut calls, read);
    for event in &read.events {
        if let Event::ToolReturned { call, outcome } = event
            && let Some(made) = calls.iter_mut().find(|made| made.id == Some(*call))
        {
            made.outcome = Some(outcome);
        }
    }
    for made in &mut calls {
        if let Some(call) = made.id {
            made.class = read.classes.get(&call).copied();
        }
    }
    Matched { calls, strays }
}

/// The calls as the `call` lines and the attached files ask for them.
fn asked_for(read: &Read) -> Vec<Made<'_>> {
    let mut calls: Vec<Made<'_>> = Vec::new();
    let mut asked: std::collections::BTreeMap<AgentId, usize> = Default::default();
    for (at, row) in read.rows.iter().enumerate() {
        let Line::Applied(event) = row else { continue };
        let mut push = |agent, tool, kind, args, host| {
            calls.push(Made {
                agent,
                tool,
                kind,
                args,
                request: asked.get(&agent).copied().unwrap_or(0),
                at,
                id: None,
                release: None,
                outcome: None,
                class: None,
                held: &[],
                host,
            });
        };
        match event {
            Event::ModelUsage { agent, .. } => {
                let count = asked.entry(*agent).or_default();
                *count = count.saturating_add(1);
            }
            Event::ModelCall {
                agent,
                tool,
                kind,
                args,
                ..
            } => push(*agent, tool.as_str(), *kind, args.as_str(), false),
            Event::ModelCalls { agent, calls: many } => {
                for one in many {
                    push(
                        *agent,
                        one.tool.as_str(),
                        one.kind,
                        one.args.as_str(),
                        false,
                    );
                }
            }
            Event::Attach(attach) => {
                for one in &attach.reads {
                    let agent = AgentId::MAIN;
                    push(agent, one.tool.as_str(), one.kind, one.args.as_str(), true);
                }
            }
            _ => {}
        }
    }
    calls
}

/// Give each call that ran its id, from the intent line that says the same.
fn intents<'a>(calls: &mut [Made<'a>], read: &'a Read) {
    for (at, row) in read.rows.iter().enumerate() {
        let Line::Intent {
            call,
            agent,
            tool,
            args,
            held,
            ..
        } = row
        else {
            continue;
        };
        let found = calls.iter_mut().find(|made| {
            made.id.is_none()
                && made.at < at
                && made.agent == *agent
                && made.tool == tool
                && made.args == args
        });
        if let Some(made) = found {
            made.id = Some(*call);
            made.held = held;
        }
    }
}

/// Give each release to its call: how many have none.
fn releases(calls: &mut [Made<'_>], read: &Read) -> usize {
    let mut strays = 0_usize;
    let mut releases: Vec<(usize, Release)> = (read.rows.iter().enumerate())
        .filter_map(|(at, row)| match row {
            Line::Released(release) => Some((at, *release)),
            _ => None,
        })
        .collect();
    releases.sort_by_key(|(_, release)| release.call.0);
    for (at, release) in releases {
        let known = calls.iter().position(|made| made.id == Some(release.call));
        let place = known.or_else(|| {
            calls.iter().position(|made| {
                made.id.is_none()
                    && made.at < at
                    && made.agent == release.agent
                    && made.kind == release.kind
            })
        });
        match place.and_then(|place| calls.get_mut(place)) {
            Some(made) => {
                made.id = Some(release.call);
                made.release = Some(release);
            }
            None => strays = strays.saturating_add(1),
        }
    }
    strays
}
