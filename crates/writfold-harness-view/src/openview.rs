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
    let right = cells(&numbers.join(" · "), room);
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
        .saturating_sub(cells(&line.text, room))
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

/// The fewest cells a command is worth showing in.
const SHOWN: usize = 6;

fn cells(text: &str, room: Room) -> usize {
    text.chars().map(room.measure).sum()
}

/// `main › task 1 · running 4m          214 lines`, above a task's output.
pub fn task_crumb(scene: &Scene, id: u64, room: Room) -> Line {
    let root = (scene.agents.iter())
        .find(|row| row.parent.is_none())
        .map_or("main", |row| row.name.as_str());
    let mut line = Line::new(Tone::Dim, root);
    line.push(Tone::Faint, " › ");
    line.push(Tone::Amber, &format!("task {id}"));
    if let Some(task) = scene.tasks.iter().find(|task| task.id == id) {
        let age = rows::tasks::age(task.age_s);
        let state = match &task.ended {
            None => format!("running {age}"),
            Some((_, how)) => format!("{how} · ran {age}"),
        };
        let lines = task.lines;
        let s = if lines == 1 { "" } else { "s" };
        line.push(Tone::Faint, " · ");
        line.push(Tone::Dim, &format!("{state} · {lines} line{s}"));
    }
    layout::fit_line(line, room)
}

/// `text` in rows of at most `width` cells, cut between any two letters:
/// a command's output keeps its spaces.
fn chunked(text: &str, room: Room) -> Vec<String> {
    let mut rows = vec![String::new()];
    let mut used = 0_usize;
    for letter in text.chars() {
        let wide = (room.measure)(letter);
        if used.saturating_add(wide) > room.width && used > 0 {
            rows.push(String::new());
            used = 0;
        }
        used = used.saturating_add(wide);
        if let Some(row) = rows.last_mut() {
            row.push(letter);
        }
    }
    rows
}

/// A task's command and what it wrote. Both are untrusted: escape
/// sequences are taken out and what is left is escaped, line by line.
pub fn task_output(command: &str, output: &str, room: Room) -> Vec<Line> {
    let line = |tone: Tone| move |text: String| Line::new(tone, text);
    let mut out: Vec<Line> = chunked(&format!("$ {}", escape(command)), room)
        .into_iter()
        .map(line(Tone::Dim))
        .collect();
    out.push(Line::new(Tone::Plain, ""));
    if output.is_empty() {
        out.push(Line::new(Tone::Faint, "no output yet"));
    }
    for written in output.lines() {
        let rows = chunked(&rows::tasks::plain(written), room).into_iter();
        out.extend(rows.map(line(Tone::Plain)));
    }
    out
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
/// A task's command is cut to what leaves the hint that follows on the row.
pub fn asked_of(scene: &Scene, item: Item, room: Room) -> Option<String> {
    match item {
        Item::Agent(agent) => asked(scene, agent),
        Item::Task(id) => {
            let task = scene.tasks.iter().find(|task| task.id == id)?;
            let question = format!("stop task {id}?");
            // `╰─ » `, the question, a space, and ` · y stops task N · esc keeps it`.
            let rest = format!("╰─ » {question}  · y stops task {id} · esc keeps it");
            let left = room.width.saturating_sub(cells(&rest, room));
            if left < SHOWN {
                return Some(question);
            }
            let command = layout::fit(
                &escape(&task.command),
                Room {
                    width: left,
                    ..room
                },
            );
            Some(format!("{question} {command}"))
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
