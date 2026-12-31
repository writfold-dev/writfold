//! The rows a permission shows between the command and the choices (#547):
//! what the rung reaches, the folders, the agent's reason, what the command
//! would have had without it, and why no wider approval is offered. Wrapped,
//! never cut past [`MOST`] rows each; `Ctrl+O` shows them whole.
use super::{
    draft::{lasting, offers_folders, wider},
    text::command_rows,
};
use crate::cells::{Measure, Room, cells, fit_line};
use crate::{
    line::{Line, Tone},
    scene::AskRow,
};
use writfold_harness::detail::Detail;

/// The most rows one fact takes.
const MOST: usize = 3;
/// The cells of a fact's name.
const NAME: usize = 9;

/// What the box says of a work folder it offers.
fn work_rows(detail: &Detail) -> Vec<(Tone, String)> {
    let mut rows = Vec::new();
    if !detail.work.is_empty() {
        let says = "once ticked, commands may write there as in the work tree, and what they change is listed; its .git stays read-only";
        rows.push((Tone::Dim, says.to_owned()));
    }
    if detail.work_meta.repos > 0 {
        let held = format!(
            "it holds {} repositories of its own; each stays read-only too",
            detail.work_meta.repos
        );
        rows.push((Tone::Amber, held));
    }
    rows
}

/// What the yes to the network of a session gives a contained command, in
/// plain words (#1297): beside it, only the agent's reason.
fn network_facts(detail: &Detail) -> Vec<(&'static str, Tone, String)> {
    let gives = [
        (
            "GIVES",
            Tone::Warn,
            "every contained command may send and receive, any host",
        ),
        (
            "CAN SEND",
            Tone::Plain,
            "the work tree, the work folders and the folders shown",
        ),
        (
            "CAN REACH",
            Tone::Plain,
            "services on this machine and on its network",
        ),
        (
            "HIDDEN",
            Tone::Plain,
            "your home folder and your sign-ins, as before",
        ),
    ];
    let why = (detail.why.iter()).map(|why| {
        let words = format!("\"{why}\" · the agent's words");
        ("WHY", Tone::Plain, words)
    });
    let until = "the session ends; asked once, and /forget ends it sooner";
    (gives.into_iter())
        .map(|(name, tone, text)| (name, tone, text.to_owned()))
        .chain(why)
        .chain([("UNTIL", Tone::Plain, until.to_owned())])
        .collect()
}

/// How long a yes to this box could last, where that needs saying.
fn scope_row(ask: &AskRow) -> &'static str {
    let detail = &ask.detail;
    // Outside is asked each time unless the operator answers for the words.
    if detail.rung == "no sandbox" {
        match wider(ask) {
            true => "asked each time, unless you answer for this exact command",
            false => "asked every time",
        }
    } else if !lasting(ask) && !offers_folders(ask) && detail.once.is_empty() {
        "only once: no wider approval can cover this call"
    } else {
        ""
    }
}

fn send_provider_facts(
    sp: &writfold_harness::detail::SendProvider,
    detail: &Detail,
) -> Vec<(&'static str, Tone, String)> {
    let mut out = vec![
        ("MODEL", Tone::Plain, sp.model.clone()),
        (
            "RECEIVES",
            Tone::Plain,
            format!(
                "{} would receive what this child reads: files of this project, command output, its task.",
                sp.name
            ),
        ),
    ];
    if let Some(why) = &detail.why {
        out.push(("WHY", Tone::Plain, format!("\"{why}\" · the agent's words")));
    }
    if !detail.without.is_empty() {
        out.push(("WITHOUT", Tone::Plain, detail.without.clone()));
    }
    out
}

fn facts(ask: &AskRow) -> Vec<(&'static str, Tone, String)> {
    let detail = &ask.detail;
    if detail.network {
        return network_facts(detail);
    }
    if let Some(sp) = ask.send_provider() {
        return send_provider_facts(sp, detail);
    }
    let mut out = Vec::new();
    let mut put = |name, tone, text: &str| {
        if !text.is_empty() {
            out.push((name, tone, text.to_owned()));
        }
    };
    if let Some((reason, fix)) = &detail.owed {
        put("OWED", Tone::Plain, reason);
        put("NEXT", Tone::Plain, fix.as_deref().unwrap_or_default());
        put(
            "IF YES",
            Tone::Plain,
            "it is not met: the rule still refuses the next call it matches, and the turn does not end settled until it is met",
        );
    }
    // More than one rung: each is named.
    if detail.rung.contains(" and ") {
        put("ASKS FOR", Tone::Warn, &detail.rung);
    }
    for row in &detail.asks {
        put("BECAUSE", Tone::Plain, row);
    }
    if !detail.shown.is_empty() {
        let shown = format!("{}: already shown this session", detail.shown.join(", "));
        put("SHOWN", Tone::Dim, &shown);
    }
    let tone = if detail.rung.contains("no sandbox") {
        Tone::Warn
    } else {
        Tone::Plain
    };
    put("REACHES", tone, &detail.adds);
    put("READS", Tone::Plain, &detail.read.join(", "));
    put("WRITES", Tone::Plain, &detail.write.join(", "));
    if detail.work_meta.own_kept {
        put(
            "KEPT",
            Tone::Dim,
            "Writfold's own folder inside it is shown empty",
        );
    }
    for (name, value) in detail.commit.iter().flat_map(|commit| &commit.rows) {
        put(name, Tone::Plain, value);
    }
    if let Some(why) = &detail.why {
        put(
            "WHY",
            Tone::Plain,
            &format!("\"{why}\" · the agent's words"),
        );
    }
    put("WITHOUT", Tone::Plain, &detail.without);
    put("INSTEAD", Tone::Plain, &detail.instead);
    for row in &detail.once {
        put("ONCE", Tone::Dim, row);
    }
    for (tone, row) in work_rows(detail) {
        put("WORK", tone, &row);
    }
    put("SCOPE", Tone::Dim, scope_row(ask));
    out
}

/// `text` as rows of at most `width` cells, broken between words; a word
/// longer than a row is cut by character.
pub(super) fn words(text: &str, width: usize, measure: Measure) -> Vec<String> {
    let mut rows: Vec<String> = Vec::new();
    let mut row = String::new();
    for word in text.split(' ') {
        let word = super::escape(word);
        if !row.is_empty()
            && cells(&row, measure)
                .saturating_add(1)
                .saturating_add(cells(&word, measure))
                > width
        {
            rows.push(std::mem::take(&mut row));
        }
        if cells(&word, measure) > width {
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
pub(super) fn lines(ask: &AskRow, room: Room, rail: Tone) -> Vec<Line> {
    let gutter: usize = cells("│  ", room.measure);
    // The names of the network's rows are longer, and keep a gap.
    let named = match ask.detail.network {
        true => NAME.saturating_add(2),
        false => NAME,
    };
    let width = room
        .width
        .saturating_sub(gutter.saturating_add(named))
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
            let mut line = Line::new(rail, "│  ");
            let name = if index == 0 { label } else { "" };
            line.push(Tone::Dim, &format!("{name:<named$}"));
            line.push(tone, &row);
            out.push(fit_line(line, room));
        }
    }
    out
}
