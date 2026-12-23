//! The whole request (`Ctrl+O` in a box, #551): everything the box
//! shows, nothing cut and nothing windowed, for a pager. The command in
//! full at the pager's width, the agent's reason, the rung, every folder,
//! what the rung adds, what the command would have had without it, and the
//! digest an answer names. A question shows its text and each option with
//! its line.
use super::text::{command_lines, command_rows};
use crate::{
    layout::{self, Room},
    line::{Line, Tone},
    scene::AskRow,
};

fn titled(title: &str, rows: &[String], out: &mut Vec<Line>, room: Room) {
    out.push(Line::new(Tone::Faint, ""));
    out.push(Line::new(Tone::Dim, title));
    for row in rows {
        out.push(layout::fit_line(
            Line::new(Tone::Plain, format!("  {row}")),
            room,
        ));
    }
}

/// The request as rows of at most the room's width.
pub fn whole(ask: &AskRow, who: &str, room: Room) -> Vec<Line> {
    let width = layout::text_width(room).saturating_sub(4).max(1);
    let wrapped = |text: &str| command_rows(text, width, room.measure);
    let mut out = vec![Line::new(Tone::Amber, format!("{who} asks"))];
    if let Some(question) = &ask.question {
        titled("question", &wrapped(&question.text), &mut out, room);
        let mut options = Vec::new();
        for (index, (label, line)) in question.options.iter().enumerate() {
            options.extend(wrapped(&format!("{}. {label}", index.saturating_add(1))));
            options.extend(wrapped(&format!("   {line}")));
        }
        titled("options", &options, &mut out, room);
        return out;
    }
    // A row that only goes on from the one above has the mark; the
    // command's own line breaks are rows without it.
    let command: Vec<String> = command_lines(&ask.subject, width.saturating_sub(2), room.measure)
        .into_iter()
        .map(|row| {
            let mark = if row.wrapped { "┆ " } else { "  " };
            format!("{mark}{}", row.text)
        })
        .collect();
    titled(
        &format!("{} (the exact bytes)", ask.tool),
        &command,
        &mut out,
        room,
    );
    let detail = &ask.detail;
    if !detail.change.is_empty() {
        let rows: Vec<String> = detail.change.iter().flat_map(|row| wrapped(row)).collect();
        titled("the change", &rows, &mut out, room);
    }
    if let Some(why) = &detail.why {
        titled("why (the agent's words)", &wrapped(why), &mut out, room);
    }
    if let Some(kept) = &detail.lasting {
        for (name, _, text) in super::facts::lasting(kept) {
            titled(name, &wrapped(&text), &mut out, room);
        }
    }
    let owed = detail.owed.clone().unwrap_or_default();
    for (name, text) in [
        ("owed", owed.0),
        ("next", owed.1.unwrap_or_default()),
        ("asks for", detail.rung.clone()),
        ("reads", detail.read.join("\n")),
        ("writes", detail.write.join("\n")),
        ("adds", detail.adds.clone()),
        ("without it", detail.without.clone()),
        ("digest (what an answer names)", detail.digest.clone()),
    ] {
        if text.is_empty() {
            continue;
        }
        let rows: Vec<String> = text.split('\n').flat_map(&wrapped).collect();
        titled(name, &rows, &mut out, room);
    }
    out
}
