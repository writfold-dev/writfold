//! Background task rows rendered in the shared agent/task table (#950).
use super::Row;
use crate::{
    line::{Line, Tone},
    scene::{Scene, TaskRow},
};
use writfold_harness::event::TaskHow as How;

/// Whole-minute age string (`running 4m`, `running 1h 05m`, `ran 3m`).
/// Never uses seconds so an idle session with a running task paints at most
/// once a minute, not once a second (#950).
pub(crate) fn age_minutes(scene: &Scene, task: &TaskRow) -> String {
    let mins = scene.task_age_ms(task) / 60_000;
    let verb = if task.running() { "running" } else { "ran" };
    if mins < 60 {
        format!("{verb} {mins}m")
    } else {
        let h = mins / 60;
        let m = mins % 60;
        format!("{verb} {h}h {m:02}m")
    }
}

/// Thousands-separated line count (`214 lines`, `1,880 lines`, `1 line`).
pub(crate) fn lines_count(count: u64) -> String {
    let digits = comma(count);
    let unit = if count == 1 { "line" } else { "lines" };
    format!("{digits} {unit}")
}

fn comma(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (idx, ch) in s.chars().enumerate() {
        let left = s.len().saturating_sub(idx);
        if idx > 0 && left.is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn task_glyph(task: &TaskRow) -> (&'static str, Tone, &'static str, Tone) {
    match task.ended {
        None if task.marked => ("○ ", Tone::Host, "WAIT  ", Tone::Host),
        None => ("○ ", Tone::Dim, "BG    ", Tone::Dim),
        Some(How::Exit { code: 0, .. } | How::Stopped(_)) => {
            ("● ", Tone::Plain, "DONE  ", Tone::Good)
        }
        Some(_) => ("✗ ", Tone::Bad, "FAIL  ", Tone::Bad),
    }
}

pub(super) fn laid_task(scene: &Scene, task: &TaskRow, focused: bool) -> Row {
    let (glyph, glyph_tone, badge, badge_tone) = task_glyph(task);
    let mut left = Line::new(Tone::Accent, if focused { "▸ " } else { "  " });
    left.push(Tone::Plain, "  ");
    left.push(glyph_tone, glyph);
    let name_tone = if task.running() {
        Tone::Plain
    } else {
        Tone::Dim
    };
    left.push(name_tone, &format!("task {}", task.id));

    let state = task.state_words();
    let detail = if !task.last_line.is_empty() {
        task.last_line.as_str()
    } else {
        task.command.as_str()
    };
    let words = if detail.is_empty() {
        state
    } else {
        format!("{state} · {detail}")
    };
    let tone = match task.ended {
        None => Tone::Dim,
        Some(How::Exit { code: 0, .. } | How::Stopped(_)) => Tone::Dim,
        Some(_) => Tone::Bad,
    };
    Row {
        left,
        model: None,
        spans: false,
        flag: String::new(),
        badge,
        badge_tone,
        words,
        tone,
        numbers: [
            None,
            Some(age_minutes(scene, task)),
            Some(lines_count(task.lines)),
        ],
        focused,
    }
}

/// Format the fold summary text for hidden agents and/or tasks (#950).
pub(super) fn fold_words(agents: usize, tasks: usize, working: usize) -> String {
    let plural = |n, one, many| format!("{n} {}", if n == 1 { one } else { many });
    let what = match (agents, tasks) {
        (a, 0) => format!("more {}", plural(a, "agent", "agents")),
        (0, t) => format!("more {}", plural(t, "task", "tasks")),
        (a, t) => format!(
            "more {} and {}",
            plural(a, "agent", "agents"),
            plural(t, "task", "tasks")
        ),
    };
    let mut words = format!("    + {what}");
    if working > 0 {
        words.push_str(&format!(" · {working} at work"));
    }
    words.push_str(" · ↓ moves through them");
    words
}
