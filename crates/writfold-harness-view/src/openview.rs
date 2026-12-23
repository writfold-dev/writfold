//! An opened agent's screen (#530): its transcript on the alternate screen
//! above the same prompt, status box and agent rows the inline session
//! has, so opening reads as a swap of the transcript alone. A breadcrumb
//! row names where the operator is.
use crate::{decide::escape, picker::Item};
use crate::{
    layout::{self, Room},
    line::{Line, Tone},
    rows,
    scene::Scene,
};
use writfold_harness::id::AgentId;

/// `main › tester · Read(src/a.rs)          48s · 3.2k tokens`: the root, the
/// opened agent, what it does, and its row's time and tokens.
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
    let (time, used) = (scene.agents.iter())
        .find(|row| row.agent == agent)
        .map_or((None, None), |row| rows::spent(scene, row));
    let numbers: Vec<String> = [time, used].into_iter().flatten().collect();
    let cells = |text: &str| text.chars().map(room.measure).sum::<usize>();
    let right = cells(&numbers.join(" · "));
    if right == 0 || room.width < right.saturating_mul(2) {
        return layout::fit_line(line, room);
    }
    let left = room.width.saturating_sub(right).saturating_sub(2);
    let mut line = layout::fit_line(
        line,
        Room {
            width: left,
            ..room
        },
    );
    let gap = room
        .width
        .saturating_sub(cells(&line.text))
        .saturating_sub(right);
    line.push(Tone::Plain, &" ".repeat(gap));
    for (at, number) in numbers.iter().enumerate() {
        if at > 0 {
            line.push(Tone::Faint, " · ");
        }
        line.push(Tone::Dim, number);
    }
    line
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
/// What the status line asks while a stop waits, for an agent or a task.
pub fn asked_of(scene: &Scene, item: Item) -> Option<String> {
    match item {
        Item::Agent(agent) => asked(scene, agent),
        Item::Task(id) => {
            let task = scene.tasks.iter().find(|task| task.id == id)?;
            Some(format!("stop task {id}? {}", escape(&task.command)))
        }
    }
}

pub fn asked(scene: &Scene, agent: AgentId) -> Option<String> {
    let row = scene.agents.iter().find(|row| row.agent == agent)?;
    Some(if row.active && row.status.contains('(') {
        format!("stop {}? {} is running", row.name, row.status)
    } else {
        format!("stop {}?", row.name)
    })
}
