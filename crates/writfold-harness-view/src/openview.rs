//! An opened agent's screen (#530): its transcript on the alternate screen
//! above the same prompt, status box and agent rows the inline session
//! has, so opening reads as a swap of the transcript alone. A breadcrumb
//! row names where the operator is.
use crate::cells::{Room, cells, fit_line};
use crate::{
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
    let right = cells(&numbers.join(" · "), room.measure);
    if right == 0 || room.width < right.saturating_mul(2) {
        return fit_line(line, room);
    }
    let left = room.width.saturating_sub(right).saturating_sub(2);
    let mut line = fit_line(
        line,
        Room {
            width: left,
            ..room
        },
    );
    let gap = room
        .width
        .saturating_sub(cells(&line.text, room.measure))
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

/// Breadcrumb for an opened background task (#950).
pub fn task_crumb(scene: &Scene, id: u64, room: Room) -> Line {
    let mut line = Line::new(Tone::Dim, "main");
    line.push(Tone::Faint, " › ");
    line.push(Tone::Host, &format!("task {id}"));
    if let Some(task) = scene.tasks.iter().find(|t| t.id == id) {
        line.push(Tone::Faint, " · ");
        line.push(Tone::Dim, &task.state_words());
        if !task.command.is_empty() {
            line.push(Tone::Faint, " · ");
            line.push(Tone::Dim, &task.command);
        }
    }
    fit_line(line, room)
}

/// The question of a stop that waits for its answer, the agent fixed by
/// identity at `x`. It names the agent only: its row is in focus under the
/// line and says what runs. Nothing when the agent is gone.
pub fn asked(scene: &Scene, agent: AgentId) -> Option<String> {
    let row = scene.agents.iter().find(|row| row.agent == agent)?;
    Some(format!("Stop {}?", row.name))
}

/// The stop confirmation question for an agent or background task (#950).
pub fn asked_item(scene: &Scene, item: crate::picker::Item) -> Option<String> {
    match item {
        crate::picker::Item::Agent(agent) => asked(scene, agent),
        crate::picker::Item::Task(id) => scene
            .tasks
            .iter()
            .find(|t| t.id == id)
            .map(|_| format!("Stop task {id}?")),
    }
}
