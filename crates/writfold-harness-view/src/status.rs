//! The status box (#560): typed fields in one order, only the keys that
//! act now, one rule for a narrow terminal.
//!
//! ```text
//! ╭─ model · branch · [confirm ·] ctx N% ▰▰▱▱▱▱▱▱ · N agents · owes: … · N uncertain calls   id
//! ╰─ » what it is doing · the keys that act now
//! ```
//!
//! A field the harness does not know is left out. Neither line wraps. The
//! first line drops, in order, until it fits: the session id, the agent
//! count, the meter's cells (`ctx N%` stays), the branch (cut with `…`,
//! then dropped), `ctx`, the mode, then the model is cut, then dropped. `owes` and
//! `uncertain` are never dropped. The second line drops whole hints from
//! the right; a hint is never cut in the middle.
use crate::{
    layout::{self, Room},
    line::{Line, Tone},
    picker::{Key, Mode},
};

/// Cells of the context meter.
const METER: usize = 8;

/// What the first line says. Everything is optional: what is not known is
/// not shown.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Fields {
    pub model: Option<String>,
    pub branch: Option<String>,
    /// Shown only in confirm mode.
    pub confirm: bool,
    /// The context used, in percent.
    pub ctx: Option<u8>,
    pub agents: Option<usize>,
    /// What the turn still owes.
    pub owes: Option<String>,
    /// Calls with an intent and no outcome.
    pub uncertain: usize,
    pub session: Option<String>,
}

/// How much of the first line is kept, from everything to the least.
#[derive(Clone, Copy)]
struct Keep {
    session: bool,
    agents: bool,
    cells: bool,
    /// How many characters of the branch, `None` for all of it.
    branch: Option<usize>,
    ctx: bool,
    confirm: bool,
    /// How many characters of the model, `None` for all of it.
    model: Option<usize>,
}

const ALL: Keep = Keep {
    session: true,
    agents: true,
    cells: true,
    branch: None,
    ctx: true,
    confirm: true,
    model: None,
};

fn cells_of(text: &str, room: Room) -> usize {
    text.chars().map(room.measure).sum()
}

/// `text` cut to `keep` characters with `…`, or whole.
fn cut(text: &str, keep: Option<usize>) -> String {
    match keep {
        Some(keep) if text.chars().count() > keep => {
            let head: String = text.chars().take(keep).collect();
            format!("{head}…")
        }
        _ => text.to_owned(),
    }
}

fn plural(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

/// The left of the first line under `keep`: the fields in their order,
/// joined by ` · `.
fn left(fields: &Fields, keep: Keep) -> Line {
    let mut line = Line::new(Tone::Faint, "╭─ ");
    let mut first = true;
    let mut sep = |line: &mut Line| {
        if !first {
            line.push(Tone::Faint, " · ");
        }
        first = false;
    };
    if let Some(model) = fields.model.as_ref().filter(|_| keep.model != Some(0)) {
        sep(&mut line);
        line.push(Tone::Accent, &cut(model, keep.model));
    }
    if let Some(branch) = fields.branch.as_ref().filter(|_| keep.branch != Some(0)) {
        sep(&mut line);
        line.push(Tone::Dim, &cut(branch, keep.branch));
    }
    if fields.confirm && keep.confirm {
        sep(&mut line);
        line.push(Tone::Accent, "confirm");
    }
    if let Some(ctx) = fields.ctx.filter(|_| keep.ctx) {
        sep(&mut line);
        line.push(Tone::Dim, &format!("ctx {ctx}%"));
        if keep.cells {
            line.push(Tone::Plain, " ");
            let full = usize::from(ctx.min(100))
                .saturating_mul(METER)
                .div_ceil(100);
            line.push(Tone::Amber, &"▰".repeat(full));
            line.push(Tone::Faint, &"▱".repeat(METER.saturating_sub(full)));
        }
    }
    if let Some(agents) = fields.agents.filter(|_| keep.agents) {
        sep(&mut line);
        line.push(Tone::Dim, &plural(agents, "agent", "agents"));
    }
    if let Some(owes) = &fields.owes {
        sep(&mut line);
        line.push(Tone::Warn, &format!("owes: {owes}"));
    }
    if fields.uncertain > 0 {
        sep(&mut line);
        let words = plural(fields.uncertain, "uncertain call", "uncertain calls");
        line.push(Tone::Warn, &words);
    }
    line
}

/// The keeps tried in order: each drops more than the one before.
fn keeps(fields: &Fields) -> Vec<Keep> {
    let mut out = vec![ALL];
    let mut keep = ALL;
    keep.session = false;
    out.push(keep);
    keep.agents = false;
    out.push(keep);
    keep.cells = false;
    out.push(keep);
    let branch = fields
        .branch
        .as_ref()
        .map_or(0, |branch| branch.chars().count());
    for chars in (0..branch).rev() {
        keep.branch = Some(chars);
        out.push(keep);
    }
    keep.ctx = false;
    out.push(keep);
    keep.confirm = false;
    out.push(keep);
    let model = fields
        .model
        .as_ref()
        .map_or(0, |model| model.chars().count());
    for chars in (0..model).rev() {
        keep.model = Some(chars);
        out.push(keep);
    }
    out
}

/// The status box's first line for `room`: never wider than it.
pub fn first(fields: &Fields, room: Room) -> Line {
    let mut fitted = None;
    for keep in keeps(fields) {
        let mut line = left(fields, keep);
        let used = cells_of(&line.text, room);
        let id = fields.session.as_ref().filter(|_| keep.session);
        let tail = id.map_or(0, |id| cells_of(id, room).saturating_add(2));
        if used.saturating_add(tail) <= room.width {
            if let Some(id) = id {
                let gap = room
                    .width
                    .saturating_sub(used)
                    .saturating_sub(cells_of(id, room));
                line.push(Tone::Plain, &" ".repeat(gap));
                line.push(Tone::Faint, id);
            }
            fitted = Some(line);
            break;
        }
    }
    // Nothing fits (a width of a few cells): cut what is left.
    fitted.unwrap_or_else(|| {
        layout::fit_line(
            left(fields, keeps(fields).last().copied().unwrap_or(ALL)),
            room,
        )
    })
}

/// A key a hint names.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Pressed {
    /// Esc at the prompt: interrupt what runs.
    Interrupt,
    /// Ctrl+O: the pager.
    Output,
    /// Ctrl+C: clear the draft, or leave.
    Clear,
    /// A scrolling key of an opened agent's transcript.
    Scroll,
    /// A key of the picker, in the mode that shows the hint.
    Pick(Key),
}

/// One hint: the keys it names and what it says.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Hint {
    pub pressed: &'static [Pressed],
    pub text: &'static str,
}

/// Who has the keys now, for the hints.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Held {
    /// The prompt: whether something is running and agent rows show.
    Prompt {
        working: bool,
        rows: bool,
    },
    List,
    Open,
}

const fn hint(pressed: &'static [Pressed], text: &'static str) -> Hint {
    Hint { pressed, text }
}

/// The keys that act in this state, and only those.
pub fn hints(held: Held) -> Vec<Hint> {
    match held {
        Held::Prompt { working, rows } => {
            let mut out = Vec::new();
            if rows {
                out.push(hint(&[Pressed::Pick(Key::Down)], "↓ agents"));
            }
            if working {
                out.push(hint(&[Pressed::Interrupt], "esc interrupt"));
            }
            out.push(hint(&[Pressed::Output], "ctrl+o output"));
            out.push(hint(&[Pressed::Clear], "ctrl+c clear, again to exit"));
            out
        }
        Held::List => vec![
            hint(
                &[Pressed::Pick(Key::Up), Pressed::Pick(Key::Down)],
                "↑↓ move",
            ),
            hint(&[Pressed::Pick(Key::Enter)], "enter open"),
            hint(&[Pressed::Pick(Key::Stop)], "x stop"),
            hint(&[Pressed::Pick(Key::Esc)], "esc back"),
        ],
        Held::Open => vec![
            hint(&[Pressed::Scroll], "↑↓ scroll"),
            hint(&[Pressed::Pick(Key::Tab)], "tab next agent"),
            hint(&[Pressed::Pick(Key::Stop)], "ctrl+x stop"),
            hint(&[Pressed::Pick(Key::Esc)], "esc back"),
        ],
    }
}

/// The picker mode a held state is.
pub fn mode_of(held: Held) -> Mode {
    match held {
        Held::Prompt { .. } => Mode::Off,
        Held::List => Mode::List,
        Held::Open => Mode::Open,
    }
}

/// The second line: `what` the session is doing (in the warning tone while
/// something is owed), then as many whole hints as fit.
pub fn second(what: &str, owed: bool, hints: &[Hint], room: Room) -> Line {
    let tone = if owed { Tone::Warn } else { Tone::Accent };
    let mut line = Line::new(Tone::Faint, "╰─ ");
    line.push(tone, "» ");
    line.push(tone, what);
    let mut used = cells_of(&line.text, room);
    if used > room.width {
        return layout::fit_line(line, room);
    }
    for hint in hints {
        let need = cells_of(hint.text, room).saturating_add(3);
        if used.saturating_add(need) > room.width {
            break;
        }
        line.push(Tone::Dim, " · ");
        line.push(Tone::Dim, hint.text);
        used = used.saturating_add(need);
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(_: char) -> usize {
        1
    }

    fn room(width: usize) -> Room {
        Room {
            width,
            measure: one,
        }
    }

    fn full() -> Fields {
        Fields {
            model: Some("fable-5.2".into()),
            branch: Some("fix/timeout-default".into()),
            confirm: true,
            ctx: Some(18),
            agents: Some(3),
            owes: Some("gate unit".into()),
            uncertain: 2,
            session: Some("s-20261218".into()),
        }
    }

    #[test]
    fn the_fields_are_in_one_order() {
        let line = first(&full(), room(200));
        assert!(line.text.starts_with(
            "╭─ fable-5.2 · fix/timeout-default · confirm · ctx 18% ▰▰▱▱▱▱▱▱ · 3 agents · owes: gate unit · 2 uncertain calls"
        ), "{}", line.text);
        assert!(line.text.ends_with("s-20261218"));
        assert!(
            line.runs()
                .any(|run| run == (Tone::Warn, "owes: gate unit"))
        );
        assert!(
            line.runs()
                .any(|run| run == (Tone::Warn, "2 uncertain calls"))
        );
        assert!(line.runs().any(|run| run == (Tone::Accent, "fable-5.2")));
    }

    #[test]
    fn a_field_that_is_not_known_is_left_out() {
        let fields = Fields {
            model: Some("m".into()),
            ..Fields::default()
        };
        assert_eq!(first(&fields, room(80)).text, "╭─ m");
        let fields = Fields {
            uncertain: 1,
            ..fields
        };
        assert_eq!(first(&fields, room(80)).text, "╭─ m · 1 uncertain call");
    }

    /// Narrow rule: the session id goes first, then the agent count, then
    /// the meter's cells, then the branch is cut, and `owes` and
    /// `uncertain` stay.
    #[test]
    fn a_narrow_line_drops_in_the_designed_order() {
        let fields = full();
        let at = |width| first(&fields, room(width)).text;
        assert!(at(130).contains("s-20261218"));
        let no_id = at(120);
        assert!(
            !no_id.contains("s-20261218") && no_id.contains("3 agents"),
            "{no_id}"
        );
        let no_agents = at(105);
        assert!(
            !no_agents.contains("agents") && no_agents.contains("▰▰"),
            "{no_agents}"
        );
        let no_cells = at(95);
        assert!(
            no_cells.contains("ctx 18%") && !no_cells.contains('▰'),
            "{no_cells}"
        );
        assert!(no_cells.contains("fix/timeout-default"), "{no_cells}");
        let cut = at(78);
        assert!(cut.contains('…') && cut.contains("fix/"), "{cut}");
        for width in [70, 60, 50, 44, 40] {
            let line = at(width);
            assert!(
                line.contains("owes: gate unit") && line.contains("2 uncertain calls"),
                "{width}: {line}"
            );
        }
    }

    #[test]
    fn at_every_width_neither_line_wraps_and_what_is_owed_is_whole() {
        let hints = hints(Held::Prompt {
            working: true,
            rows: true,
        });
        for width in 40..=120 {
            for fields in [
                full(),
                Fields {
                    uncertain: 0,
                    ..full()
                },
                Fields {
                    owes: None,
                    ..full()
                },
            ] {
                let top = first(&fields, room(width));
                let used = top.text.chars().count();
                assert!(used <= width, "{width}: {used} {}", top.text);
                if let Some(owes) = &fields.owes {
                    assert!(
                        top.text.contains(&format!("owes: {owes}")),
                        "{width}: {}",
                        top.text
                    );
                }
                if fields.uncertain > 0 {
                    assert!(
                        top.text.contains("2 uncertain calls"),
                        "{width}: {}",
                        top.text
                    );
                }
            }
            let bottom = second("writing", false, &hints, room(width));
            assert!(
                bottom.text.chars().count() <= width,
                "{width}: {}",
                bottom.text
            );
        }
    }

    #[test]
    fn the_second_line_drops_whole_hints_from_the_right() {
        let all = hints(Held::Prompt {
            working: true,
            rows: true,
        });
        let line = second("writing", false, &all, room(200));
        assert_eq!(
            line.text,
            "╰─ » writing · ↓ agents · esc interrupt · ctrl+o output · ctrl+c clear, again to exit"
        );
        for width in 12..120 {
            let line = second("writing", false, &all, room(width));
            for hint in &all {
                let shown = line.text.contains(hint.text);
                let starts = hint.text.split(' ').next().unwrap_or_default();
                let begun = line.text.contains(&format!("· {starts}"));
                assert!(shown || !begun, "{width}: a hint was cut: {}", line.text);
            }
        }
    }

    #[test]
    fn idle_has_no_interrupt_and_the_list_and_open_view_have_their_own_keys() {
        let idle = hints(Held::Prompt {
            working: false,
            rows: false,
        });
        assert!(idle.iter().all(|hint| hint.text != "esc interrupt"));
        assert!(idle.iter().all(|hint| hint.text != "↓ agents"));
        let list: Vec<&str> = hints(Held::List).iter().map(|hint| hint.text).collect();
        assert_eq!(list, ["↑↓ move", "enter open", "x stop", "esc back"]);
        assert!(
            hints(Held::Open)
                .iter()
                .any(|hint| hint.text == "ctrl+x stop")
        );
    }

    #[test]
    fn the_second_line_is_warned_while_something_is_owed() {
        let line = second("ended with work owed", true, &[], room(80));
        assert!(
            line.runs()
                .any(|run| run == (Tone::Warn, "» ended with work owed"))
        );
    }
}
