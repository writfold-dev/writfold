//! The wrong-folder start refusal screen (#952, `docs/design/start.md`):
//! shown on a terminal when started in `$HOME`, a folder that holds `$HOME`,
//! or `/`, before any provider request or journal is created.
//!
//! Pure layout: `(WrongScreen, Room, height) -> Vec<Line>`.
use crate::cells::{Look, Room, cells, fit, fit_line, rows};
use crate::decide::escape;
use crate::line::{Fill, Line, Tone};

/// Why the starting folder was refused (#936, #952).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WrongKind {
    Home,
    HoldsHome,
    Root,
}

impl WrongKind {
    pub fn first_part(self) -> &'static str {
        match self {
            WrongKind::Home => "✗ not started: the work tree would be your home folder",
            WrongKind::HoldsHome => {
                "✗ not started: the work tree would be a folder that holds your home folder"
            }
            WrongKind::Root => "✗ not started: the work tree would be the root directory",
        }
    }

    pub fn place_warning(self) -> &'static str {
        match self {
            WrongKind::Home => "your home folder, not a project",
            WrongKind::HoldsHome => "holds your home folder, not a project",
            WrongKind::Root => "the root directory, not a project",
        }
    }
}

/// One row of the project list or path completion list (#952).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ProjectRow {
    /// Display folder (`~`-shortened).
    pub folder: String,
    /// Current Git branch, or `"a repository · BRANCH"` / `"not a repository"` in path mode.
    pub branch: Option<String>,
    /// Date of the last session (e.g. `"21 Dec 14:02"`), omitted in path mode.
    pub date: Option<String>,
    /// First prompt of the last session, omitted in path mode and at narrow widths.
    pub prompt: Option<String>,
    /// Non-selectable row reason (folder is gone, or would itself be refused).
    pub off_reason: Option<String>,
}

/// Everything the wrong-folder start screen renders (#952).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct WrongScreen {
    pub version: String,
    pub kind: Option<WrongKind>,
    /// Full display path of `cwd` (`here` row).
    pub here: String,
    /// Actionable `next:` line (last part of the 4-part refusal).
    pub next_cmd: String,
    /// Current prompt input (filter or typed path).
    pub input: String,
    /// Rows currently visible in the list (already filtered).
    pub rows: Vec<ProjectRow>,
    /// Number of additional rows not shown due to window cap.
    pub more: usize,
    /// Focused index within `rows`.
    pub focus: usize,
    /// Whether the list is currently showing path completions rather than known projects.
    pub path_mode: bool,
    /// Optional refusal/fault note under the prompt (e.g. refused typed folder or unreadable file).
    pub note: Option<String>,
    /// Short place label in the status footer (`~`, `/`, etc.).
    pub place_label: String,
}

const MAX_VISIBLE: usize = 8;

/// Render the entire wrong-folder start screen for `room` and `height`.
pub fn paint(screen: &WrongScreen, room: Room, height: usize) -> Vec<Line> {
    let mut out = Vec::new();
    let kind = screen.kind.unwrap_or(WrongKind::Home);
    let head = Line::parts(&[
        (Tone::Host, "◆ "),
        (Tone::Strong, "Writfold"),
        (Tone::Plain, &format!(" {}", escape(&screen.version))),
    ]);
    out.push(fit_line(head, room));
    // Four-part refusal (#952, docs/design/language.md#a-refusal), never cut.
    rows(
        &mut out,
        Look::new("  ⎿ ", "      ", Tone::Faint, Tone::Bad),
        kind.first_part(),
        room,
    );
    rows(
        &mut out,
        Look::new("    rule  ", "          ", Tone::Dim, Tone::Plain),
        "the sandbox hides the home folder, so it is never the tree an agent works in",
        room,
    );
    rows(
        &mut out,
        Look::new("    here  ", "          ", Tone::Dim, Tone::Dim),
        &escape(&screen.here),
        room,
    );
    rows(
        &mut out,
        Look::new("    next: ", "          ", Tone::Warn, Tone::Warn),
        &escape(&screen.next_cmd),
        room,
    );
    // Prompt between two horizontal rules.
    let rule = Line::new(Tone::Faint, "─".repeat(room.width));
    out.push(fit_line(rule.clone(), room));
    let prompt_text = escape(&screen.input);
    let mut prompt = Line::new(Tone::Accent, "❯ ");
    prompt.push(Tone::Plain, &prompt_text);
    out.push(fit_line(prompt, room));
    out.push(fit_line(rule, room));
    if let Some(note) = &screen.note {
        rows(
            &mut out,
            Look::new("  ", "  ", Tone::Bad, Tone::Bad),
            &escape(note),
            room,
        );
    }
    paint_list(&mut out, screen, room, height);
    paint_footer(&mut out, screen, kind, room);
    out
}

fn paint_list(out: &mut Vec<Line>, screen: &WrongScreen, room: Room, height: usize) {
    let header = match (screen.path_mode, room.width < 70) {
        (true, true) => "  folders · tab completes",
        (true, false) => "  folders · tab completes · enter starts there · esc leaves",
        (false, true) => "  projects with a session on this machine",
        (false, false) => {
            "  projects with a session on this machine · enter starts there · esc leaves"
        }
    };
    out.push(fit_line(Line::new(Tone::Dim, header), room));
    let cap = height
        .saturating_sub(out.len().saturating_add(4))
        .clamp(1, MAX_VISIBLE);
    let shown: Vec<&ProjectRow> = screen.rows.iter().take(cap).collect();
    let hidden = screen
        .rows
        .len()
        .saturating_sub(shown.len())
        .saturating_add(screen.more);
    let folder_col = shown
        .iter()
        .map(|r| cells(&escape(&r.folder), room.measure))
        .max()
        .unwrap_or(0)
        .min(room.width.saturating_div(2).max(12));
    let branch_col = shown
        .iter()
        .filter(|r| r.off_reason.is_none())
        .filter_map(|r| r.branch.as_deref())
        .map(|b| cells(&escape(b), room.measure))
        .max()
        .unwrap_or(0)
        .min(24);
    for (idx, row) in shown.iter().enumerate() {
        out.push(paint_row(
            row,
            idx == screen.focus && row.off_reason.is_none(),
            (folder_col, branch_col),
            room,
        ));
    }
    if hidden > 0 {
        let more = format!("  … {hidden} more · type to filter, or type a folder");
        out.push(fit_line(Line::new(Tone::Dim, more), room));
    }
}

fn paint_row(
    row: &ProjectRow,
    focused: bool,
    (folder_col, branch_col): (usize, usize),
    room: Room,
) -> Line {
    let measure = room.measure;
    let folder = escape(&row.folder);
    let mut line = if row.off_reason.is_some() {
        Line::new(Tone::Dim, "- ")
    } else if focused {
        Line::new(Tone::Accent, "▸ ")
    } else {
        Line::new(Tone::Plain, "  ")
    };
    let folder_shown = fit(
        &folder,
        Room {
            width: folder_col,
            ..room
        },
    );
    let pad_f = folder_col.saturating_sub(cells(&folder_shown, measure));
    if let Some(reason) = &row.off_reason {
        line.push(Tone::Dim, &folder_shown);
        line.push(Tone::Dim, &" ".repeat(pad_f.saturating_add(2)));
        line.push(Tone::Dim, &escape(reason));
        return fit_line(line, room);
    }
    line.push(Tone::Plain, &folder_shown);
    let used = 2usize
        .saturating_add(cells(&folder_shown, measure))
        .saturating_add(pad_f);
    paint_row_meta(&mut line, row, (used, pad_f, branch_col), room);
    let line = if focused {
        line.filled(Fill::Focus)
    } else {
        line
    };
    fit_line(line, room)
}

fn paint_row_meta(
    line: &mut Line,
    row: &ProjectRow,
    (used, pad_f, branch_col): (usize, usize, usize),
    room: Room,
) {
    let Some(branch) = &row.branch else {
        return;
    };
    let measure = room.measure;
    let b_room = room.width.saturating_sub(used.saturating_add(2));
    if b_room == 0 {
        return;
    }
    let b_shown = fit(
        &escape(branch),
        Room {
            width: branch_col.min(b_room),
            ..room
        },
    );
    let b_w = cells(&b_shown, measure);
    let pad_b = branch_col.saturating_sub(b_w);
    line.push(Tone::Plain, &" ".repeat(pad_f.saturating_add(2)));
    line.push(Tone::Dim, &b_shown);
    let used = used.saturating_add(2).saturating_add(b_w);
    let after_b = pad_b.saturating_add(2);
    // Date and prompt drop cleanly at narrow widths (prompt first, then date).
    let Some(date) = &row.date else {
        return;
    };
    let d = escape(date);
    let d_w = cells(&d, measure);
    if used.saturating_add(after_b).saturating_add(d_w) > room.width {
        return;
    }
    line.push(Tone::Dim, &" ".repeat(after_b));
    line.push(Tone::Dim, &d);
    let used = used.saturating_add(after_b).saturating_add(d_w);
    let Some(prompt) = &row.prompt else {
        return;
    };
    let rem = room.width.saturating_sub(used.saturating_add(2));
    if rem >= 8 {
        let p = fit(&escape(prompt), Room { width: rem, ..room });
        line.push(Tone::Dim, "  ");
        line.push(Tone::Dim, &p);
    }
}

fn paint_footer(out: &mut Vec<Line>, screen: &WrongScreen, kind: WrongKind, room: Room) {
    let place = if screen.place_label.is_empty() {
        "~".to_owned()
    } else {
        escape(&screen.place_label)
    };
    let row1 = Line::parts(&[
        (Tone::Faint, "  "),
        (Tone::Strong, &place),
        (Tone::Faint, " · "),
        (Tone::Warn, kind.place_warning()),
    ]);
    out.push(fit_line(row1, room));
    let mut row2 = Line::parts(&[(Tone::Warn, "  » not started"), (Tone::Faint, "   ")]);
    if room.width >= 72 {
        if screen.path_mode {
            row2.push(Tone::Plain, "TAB");
            row2.push(Tone::Dim, " complete   ");
        } else {
            row2.push(Tone::Plain, "↑↓");
            row2.push(Tone::Dim, " move   ");
        }
    }
    row2.push(Tone::Plain, "ENTER");
    row2.push(Tone::Dim, " start there   ");
    row2.push(Tone::Plain, "ESC");
    row2.push(Tone::Dim, " leave");
    out.push(fit_line(row2, room));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cells::Draw;

    fn sample() -> WrongScreen {
        WrongScreen {
            version: "0.7.0".into(),
            kind: Some(WrongKind::Home),
            here: "/home/u".into(),
            next_cmd: "choose a project below, or leave and start inside one: cd ~/work/harbor && writfold".into(),
            input: String::new(),
            rows: vec![
                ProjectRow {
                    folder: "~/work/harbor".into(),
                    branch: Some("fix/timeout-default".into()),
                    date: Some("21 Dec 14:02".into()),
                    prompt: Some("Restore the 5 ms default in config.rs".into()),
                    off_reason: None,
                },
                ProjectRow {
                    folder: "~/work/old-gateway".into(),
                    off_reason: Some("the folder is gone".into()),
                    ..ProjectRow::default()
                },
            ],
            more: 3,
            focus: 0,
            path_mode: false,
            note: None,
            place_label: "~".into(),
        }
    }

    #[test]
    fn renders_at_100_and_60_columns_and_in_ascii_within_width() {
        let screen = sample();
        for (width, ascii) in [(100, false), (60, false), (100, true)] {
            let room = Room {
                draw: if ascii { Draw::Marks } else { Draw::Full },
                width,
                measure: if ascii {
                    crate::tape::ascii_cells
                } else {
                    crate::tape::cells
                },
            };
            let lines = paint(&screen, room, 24);
            let joined: String = lines
                .iter()
                .map(|l| {
                    if ascii {
                        crate::glyph::plain_text(&l.text)
                    } else {
                        l.text.clone()
                    }
                })
                .collect::<Vec<_>>()
                .join("\n");
            assert!(joined.contains("not started: the work tree would be your home folder"));
            assert!(joined.contains("next:"));
            assert!(joined.contains("~/work/harbor"));
            assert!(joined.contains("fix/timeout-default"));
            assert!(joined.contains("the folder is gone"));
            if width == 60 {
                assert!(!joined.contains("Restore the 5 ms default"), "{joined}");
            } else {
                assert!(joined.contains("Restore the 5 ms default"), "{joined}");
            }
            for l in &lines {
                let text = if ascii {
                    crate::glyph::plain_text(&l.text)
                } else {
                    l.text.clone()
                };
                assert!(
                    cells(&text, crate::tape::cells) <= width,
                    "w={width} ascii={ascii}: {text:?}"
                );
            }
        }
    }
}
