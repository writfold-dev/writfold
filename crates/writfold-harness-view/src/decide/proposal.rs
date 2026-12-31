//! Confirmation box body for `merge {"from": "change:N"}` proposed by a
//! `compose` script (#1865): summary of exact files and place counts, plus a
//! `d` toggle to inspect the full scrollable diff before deciding.
use super::{
    Draft,
    draft::Row,
    facts,
    paint::Page,
    text::{self, CommandRow},
};
use crate::cells::Room;
use crate::line::{Fill, Line, Tone};
use writfold_harness::detail::ProposalDetail;

/// Maximum files listed before summarizing the rest as `... N more`.
const MAX_SHOWN_FILES: usize = 3;
/// When more than [`MAX_SHOWN_FILES`] files change, show this many leading rows.
const HEAD_FILES: usize = 2;

/// Diff rows wrapped to `room` when `d` is toggled on.
pub(super) fn diff_rows(change: &[String], room: Room) -> Vec<CommandRow> {
    let width = Page::new(room).width(2);
    let mut out = Vec::new();
    for row in change {
        let fill = if row.starts_with("--- ") || row.starts_with("+++ ") || row.starts_with("@@ ") {
            Fill::None
        } else if row.starts_with('-') {
            Fill::Removed
        } else if row.starts_with('+') {
            Fill::Added
        } else {
            Fill::None
        };
        for part in text::command_lines(row, width, room.measure) {
            out.push(CommandRow { fill, ..part });
        }
    }
    out
}

/// How many scrollable rows the proposal box currently displays.
pub(super) fn total_rows(draft: &Draft, change: &[String], room: Room) -> usize {
    if draft.show_diff {
        diff_rows(change, room).len().max(1)
    } else {
        1
    }
}

fn title(prop: &ProposalDetail, page: &mut Page) {
    let head = match prop.why.as_deref().filter(|w| !w.trim().is_empty()) {
        Some(why) => format!(
            "merge · {}, proposed by a script · {}",
            text::escape(&prop.id),
            text::escape(why.trim())
        ),
        None => format!("merge · {}, proposed by a script", text::escape(&prop.id)),
    };
    let width = page.width(0);
    for row in facts::words(&head, width, page.room.measure) {
        page.row(&[(Tone::Strong, &row)]);
    }
}

fn summary_body(prop: &ProposalDetail, page: &mut Page) {
    let width = page.width(0);
    let times = if prop.looks == 1 { "time" } else { "times" };
    let looked = format!(
        "The script looked {} {times} and changed nothing.",
        prop.looks
    );
    for row in facts::words(&looked, width, page.room.measure) {
        page.row(&[(Tone::Plain, &row)]);
    }
    for row in facts::words(
        "Take exactly this, decided together before the first write:",
        width,
        page.room.measure,
    ) {
        page.row(&[(Tone::Dim, &row)]);
    }
    let file_word = if prop.files.len() == 1 {
        "file"
    } else {
        "files"
    };
    let place_word = if prop.total_places == 1 {
        "place"
    } else {
        "places"
    };
    let counts = format!(
        "  {} {file_word}, {} {place_word}",
        prop.files.len(),
        prop.total_places
    );
    page.row(&[(Tone::Strong, &counts)]);
    let shown = if prop.files.len() > MAX_SHOWN_FILES {
        HEAD_FILES
    } else {
        prop.files.len()
    };
    for (path, places) in prop.files.iter().take(shown) {
        let pword = if *places == 1 { "place" } else { "places" };
        let entry = format!("    {}   {places} {pword}", text::escape(path));
        for row in facts::words(&entry, width, page.room.measure) {
            page.row(&[(Tone::Plain, &row)]);
        }
    }
    let more = prop.files.len().saturating_sub(shown);
    if more > 0 {
        page.row(&[(Tone::Dim, &format!("    ... {more} more"))]);
    }
    for note in [
        "Refused whole if one of these files, or a file the script read, has moved.",
        "Afterwards /undo takes it back.  Nothing runs.  Nothing is sent.",
    ] {
        for row in facts::words(note, width, page.room.measure) {
            page.row(&[(Tone::Dim, &row)]);
        }
    }
}

fn diff_body(draft: &Draft, prop: &ProposalDetail, change: &[String], page: &mut Page) {
    let width = page.width(0);
    let fword = if prop.files.len() == 1 {
        "file"
    } else {
        "files"
    };
    let pword = if prop.total_places == 1 {
        "place"
    } else {
        "places"
    };
    let lead = format!(
        "{} {fword}, {} {pword} · diff (press d for summary)",
        prop.files.len(),
        prop.total_places
    );
    for row in facts::words(&lead, width, page.room.measure) {
        page.row(&[(Tone::Dim, &row)]);
    }
    let all = diff_rows(change, page.room);
    let window = draft.window;
    let rail = page.rail();
    for row in all.iter().skip(draft.scroll).take(window) {
        let (lead_tone, lead_mark) = if row.wrapped {
            (Tone::Faint, "┆ ")
        } else {
            (Tone::Faint, "  ")
        };
        let mut line = Line::new(rail, "│  ");
        line.push(lead_tone, lead_mark);
        line.push(Tone::Strong, &row.text);
        if row.fill != Fill::None {
            line = line.filled(row.fill);
        }
        page.push(line);
    }
    if all.len() > window {
        let end = draft.scroll.saturating_add(window).min(all.len());
        let from = draft.scroll.saturating_add(1);
        let more = format!("rows {from}-{end} of {}", all.len());
        for row in facts::words(&more, page.width(2), page.room.measure) {
            page.row(&[(Tone::Dim, "  "), (Tone::Dim, &row)]);
        }
    }
}

fn choices(draft: &Draft, focused: Option<Row>, page: &mut Page) {
    let toggle = if draft.show_diff {
        "d  summary"
    } else {
        "d  the diff"
    };
    let hint = format!("y  take it   {toggle}   n  leave it");
    for row in facts::words(&hint, page.width(0), page.room.measure) {
        page.row(&[(Tone::Dim, &row)]);
    }
    let yes_head = [(Tone::Dim, "[1] "), (Tone::Good, "YES    ")];
    page.choice_text(
        0,
        focused == Some(Row::Yes),
        &yes_head,
        (Tone::Dim, "take it"),
    );
    let no_head = [(Tone::Dim, "[2] "), (Tone::Bad, "NO     ")];
    let no_tone = if focused == Some(Row::No) {
        Tone::Plain
    } else {
        Tone::Dim
    };
    page.choice_text(1, focused == Some(Row::No), &no_head, (no_tone, "leave it"));
    let on_say = focused == Some(Row::Say);
    if !on_say && draft.typed.is_empty() {
        let head = [(Tone::Dim, "[3] "), (Tone::Strong, "OTHER  ")];
        page.choice_text(
            2,
            false,
            &head,
            (Tone::Dim, "leave it, and say what to do instead"),
        );
        return;
    }
    let width = page.width(14);
    let mut typed = text::command_rows(&draft.typed, width, page.room.measure);
    if on_say && let Some(last) = typed.last_mut() {
        last.push('█');
    }
    for (index, row) in typed.iter().enumerate() {
        if index == 0 {
            page.choice(
                2,
                on_say,
                &[
                    (Tone::Dim, "[3] "),
                    (Tone::Strong, "OTHER  "),
                    (Tone::Plain, row),
                ],
            );
        } else {
            page.row(&[(Tone::Plain, "             "), (Tone::Plain, row)]);
        }
    }
}

/// Paint the body of a `merge · change:N` proposal confirmation box.
pub(super) fn lines(
    draft: &Draft,
    prop: &ProposalDetail,
    change: &[String],
    focused: Option<Row>,
    page: &mut Page,
) {
    title(prop, page);
    if draft.show_diff {
        diff_body(draft, prop, change, page);
    } else {
        summary_body(prop, page);
    }
    page.divider();
    choices(draft, focused, page);
}
