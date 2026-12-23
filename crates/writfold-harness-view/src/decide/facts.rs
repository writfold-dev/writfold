//! The rows a permission shows between the command and the choices (#547):
//! what the rung reaches, the folders, the agent's reason, what the command
//! would have had without it, and why no wider approval is offered. Wrapped,
//! never cut past [`MOST`] rows each; `Ctrl+O` shows them whole.
use super::{draft::wider, text::command_rows};
use crate::{
    layout::{self, Room},
    line::{Line, Tone},
    scene::AskRow,
};
use writfold_harness::detail::Lasting;

/// The most rows one fact takes.
const MOST: usize = 3;
/// The cells of a fact's name.
const NAME: usize = 9;

fn facts(ask: &AskRow) -> Vec<(&'static str, Tone, String)> {
    let detail = &ask.detail;
    let mut out = Vec::new();
    let mut put = |name, tone, text: &str| {
        if !text.is_empty() {
            out.push((name, tone, text.to_owned()));
        }
    };
    if let Some((reason, fix)) = &detail.owed {
        put("owed", Tone::Plain, reason);
        put("next", Tone::Plain, fix.as_deref().unwrap_or_default());
        put(
            "if yes",
            Tone::Plain,
            "it is not met: the rule still refuses the next call it matches, and the turn does not end settled until it is met",
        );
    }
    // More than one rung: each is named.
    if detail.rung.contains(" and ") {
        put("asks for", Tone::Warn, &detail.rung);
    }
    for row in &detail.asks {
        put("because", Tone::Plain, row);
    }
    if !detail.shown.is_empty() {
        let shown = format!("{}: already shown this session", detail.shown.join(", "));
        put("shown", Tone::Dim, &shown);
    }
    let tone = if detail.rung.contains("no sandbox") {
        Tone::Warn
    } else {
        Tone::Plain
    };
    // A command that keeps running is said by what it keeps, not by rungs.
    let kept = detail.lasting.as_ref().map(lasting);
    for (name, tone, text) in kept.iter().flatten() {
        put(name, *tone, text);
    }
    if kept.is_none() {
        put("reaches", tone, &detail.adds);
    }
    put("reads", Tone::Plain, &detail.read.join(", "));
    put("writes", Tone::Plain, &detail.write.join(", "));
    if let Some(why) = &detail.why {
        put(
            "why",
            Tone::Plain,
            &format!("\"{why}\" · the agent's words"),
        );
    }
    if detail.lasting.is_none() {
        put("without", Tone::Plain, &detail.without);
    }
    for row in &detail.once {
        put("once", Tone::Dim, row);
    }
    if !wider(ask) && detail.offered.is_empty() && detail.once.is_empty() {
        put(
            "scope",
            Tone::Dim,
            "only once: no wider approval can cover this call",
        );
    }
    out
}

/// What a command that keeps running lasts, writes and reaches (#989).
pub(super) fn lasting(kept: &Lasting) -> [(&'static str, Tone, String); 3] {
    let lasts = format!(
        "after this turn ends, for {} hours at most; it ends with this session",
        kept.hours
    );
    let writes = match &kept.writable {
        None => "only folders Git ignores; the rest of the work tree is read-only".to_owned(),
        Some(folders) if folders.is_empty() => {
            "nothing in the work tree: it is read-only".to_owned()
        }
        Some(folders) => format!(
            "only {}/ (ignored by Git); the rest of the work tree is read-only",
            folders.join("/, ")
        ),
    };
    let (tone, network) = if kept.network {
        (
            Tone::Warn,
            "yes: the internet and whatever listens on this machine; a port it opens can be reached from this machine",
        )
    } else {
        (
            Tone::Plain,
            "no: nothing outside its sandbox can reach a port it opens",
        )
    };
    [
        ("lasts", Tone::Warn, lasts),
        ("writes", Tone::Plain, writes),
        ("network", tone, network.to_owned()),
    ]
}

/// `text` as rows of at most `width` cells, broken between words; a word
/// longer than a row is cut by character.
pub(super) fn words(text: &str, width: usize, measure: layout::Measure) -> Vec<String> {
    let cells = |word: &str| word.chars().map(measure).sum::<usize>();
    let mut rows: Vec<String> = Vec::new();
    let mut row = String::new();
    for word in text.split(' ') {
        let word = super::escape(word);
        if !row.is_empty() && cells(&row).saturating_add(1).saturating_add(cells(&word)) > width {
            rows.push(std::mem::take(&mut row));
        }
        if cells(&word) > width {
            let mut cut = command_rows(&word, width, measure);
            let last = cut.pop().unwrap_or_default();
            rows.append(&mut cut);
            row = last;
            continue;
        }
        if !row.is_empty() {
            row.push(' ');
        }
        row.push_str(&word);
    }
    rows.push(row);
    rows
}

/// The facts as rows, wrapped to the room.
pub(super) fn lines(ask: &AskRow, room: Room) -> Vec<Line> {
    let gutter: usize = "│  ".chars().map(room.measure).sum();
    let width = room
        .width
        .saturating_sub(gutter.saturating_add(NAME))
        .max(1);
    let mut out = Vec::new();
    for (label, tone, text) in facts(ask) {
        let mut rows = words(&text, width, room.measure);
        if rows.len() > MOST {
            rows.truncate(MOST);
            if let Some(last) = rows.last_mut() {
                last.push('…');
            }
        }
        for (index, row) in rows.into_iter().enumerate() {
            let mut line = Line::new(Tone::Faint, "│  ");
            let name = if index == 0 { label } else { "" };
            line.push(Tone::Dim, &format!("{name:<NAME$}"));
            line.push(tone, &row);
            out.push(layout::fit_line(line, room));
        }
    }
    out
}
