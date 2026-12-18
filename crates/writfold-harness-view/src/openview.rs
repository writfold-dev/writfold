//! An opened agent's screen (#530): its transcript on the alternate screen
//! above the same prompt, status box and agent rows the inline session
//! has, so opening reads as a swap of the transcript alone. A breadcrumb
//! row names where the operator is.
use crate::{
    layout::{self, Room},
    line::{Line, Tone},
    scene::Scene,
};
use writfold_harness::id::AgentId;

/// `main › tester · working`: the root, the opened agent, what it does.
pub fn crumb(scene: &Scene, agent: AgentId, room: Room) -> Line {
    let name = |id: AgentId| {
        (scene.agents.iter())
            .find(|row| row.agent == id)
            .map_or("agent", |row| row.name.as_str())
    };
    let root = (scene.agents.iter())
        .find(|row| row.parent.is_none())
        .map_or(AgentId::MAIN, |row| row.agent);
    let status = (scene.agents.iter())
        .find(|row| row.agent == agent)
        .map_or("", |row| row.status.as_str());
    let mut line = Line::new(Tone::Dim, name(root));
    line.push(Tone::Faint, " › ");
    line.push(Tone::Amber, name(agent));
    if !status.is_empty() {
        line.push(Tone::Faint, " · ");
        line.push(Tone::Dim, status);
    }
    layout::fit_line(line, room)
}

/// The second status line's words while an agent is open:
/// `tester · rows 1–10 of 10, following`.
pub fn doing(name: &str, (from, end, following): (usize, usize, bool), total: usize) -> String {
    let follow = if following { ", following" } else { "" };
    format!("{name} · rows {from}–{end} of {total}{follow}")
}

/// What the second status line says while a stop waits for its answer:
/// `stop tester? Run(cargo test) is running`, the agent fixed by identity
/// at `x`. Nothing when the agent is gone.
pub fn asked(scene: &Scene, agent: AgentId) -> Option<String> {
    let row = scene.agents.iter().find(|row| row.agent == agent)?;
    Some(if row.active && row.status.contains('(') {
        format!("stop {}? {} is running", row.name, row.status)
    } else {
        format!("stop {}?", row.name)
    })
}
