//! The table of `/mode`: what each kind of call does in one mode, and who
//! says so.
use super::{Here, MARGIN, name, set};
use crate::cells::{Room, cells, fit_line, wrap};
use crate::line::{Line, Tone};
use writfold_harness::event::{By, Lasts, Mode, ModesShown, Now, Row, Says, mode_within};

/// The cell the column `now` starts at.
const NOW: usize = 17;
/// The cell the column `set by` starts at, counted from the right edge: the
/// longest of its words and a margin, and more where the screen is wide.
fn by_at(room: Room) -> usize {
    let wide = match room.width {
        100.. => 42,
        70..100 => 26,
        _ => 20,
    };
    room.width.saturating_sub(wide)
}

fn label(row: Row) -> &'static str {
    match row {
        Row::Change => "change",
        Row::Commit => "commit",
        Row::Network => "network",
        Row::Web => "web, new site",
        Row::ReadOutside => "read outside",
        Row::SignIn => "read a sign-in",
        Row::WriteOutside => "write outside",
        Row::Push => "push",
        Row::Publish => "publish",
        Row::Delivery => "delivery",
        Row::Outside => "outside",
        Row::Reserved => ".git, the KB",
    }
}

fn who(by: &[By]) -> &'static str {
    // Two are named only where both files turn a thing off.
    if by.len() > 1 {
        return "both files";
    }
    match by.first() {
        Some(By::OwnFile) => "your file",
        Some(By::Project) => "the project's file",
        Some(By::Rule(..)) => "a rule",
        Some(By::Reserved) => "a reserved place",
        Some(By::Answer(..)) => "you",
        Some(By::NoOperator) => "nobody can answer",
        Some(By::Parent) => "the parent's grants",
        // No statement, or the mode's own.
        Some(By::Mode(..) | By::Nobody) | None => "the mode",
    }
}

/// The words of the column `now`, the longest first.
fn said(says: &Says, allowed: usize) -> (Tone, &'static str, Vec<String>) {
    match says.now {
        Now::Refused => (Tone::Bad, "✗", vec!["never".to_owned()]),
        Now::Runs => {
            let more = match says.row {
                Row::Commit => Some("runs, on this machine"),
                Row::Network => Some("runs, any host"),
                Row::Outside => Some("runs, as you"),
                Row::Change
                | Row::Web
                | Row::ReadOutside
                | Row::SignIn
                | Row::WriteOutside
                | Row::Push
                | Row::Publish
                | Row::Delivery
                | Row::Reserved => None,
            };
            let all = more.into_iter().chain(["runs"]);
            (Tone::Good, "✓", all.map(str::to_owned).collect())
        }
        Now::Asks => {
            let often = match says.lasts {
                Lasts::Once => "asks every time",
                Lasts::Command => "asks once a command",
                Lasts::Site => "asks once a site",
                Lasts::Folder => "asks once a folder",
                Lasts::Branch => "asks once a branch",
                Lasts::Session => "asks once a session",
            };
            let mut all = vec![often.to_owned(), "asks".to_owned()];
            if allowed > 0 && says.lasts != Lasts::Once {
                let yes = format!("{allowed} allowed");
                let with = |words: &String| format!("{words} · {yes}");
                all = all
                    .iter()
                    .map(with)
                    .chain([format!("asks · {yes}")])
                    .collect();
            }
            (Tone::Warn, "!", all)
        }
    }
}

/// One row: its label, what happens and, where there is room, who says so.
fn row(label: &str, (tone, mark, forms): (Tone, &str, Vec<String>), by: &str, room: Room) -> Line {
    let mut line = Line::new(Tone::Plain, "  ");
    line.push(Tone::Plain, label);
    set(&mut line, NOW, (tone, mark), room);
    line.push(Tone::Plain, " ");
    let at = by_at(room);
    let end = at.saturating_sub(1);
    let used = cells(&line.text, room.measure);
    let fits = |words: &&String| used.saturating_add(cells(words, room.measure)) <= end;
    if let Some(words) = forms.iter().find(fits).or(forms.last()) {
        line.push(Tone::Plain, words);
    }
    let at = at.max(cells(&line.text, room.measure).saturating_add(MARGIN));
    set(&mut line, at, (Tone::Dim, by), room);
    fit_line(line, room)
}

/// The table's head.
pub(super) fn header(mode: Mode, room: Room) -> Line {
    let mut line = Line::new(Tone::Plain, "  ");
    line.push(Tone::Strong, "In ");
    line.push(Tone::Strong, name(mode));
    set(&mut line, NOW, (Tone::Dim, "now"), room);
    set(&mut line, by_at(room), (Tone::Dim, "set by"), room);
    fit_line(line, room)
}

fn prose(tone: Tone, text: &str, room: Room) -> impl Iterator<Item = Line> {
    let wide = room.width.saturating_sub(MARGIN.saturating_mul(2));
    let rows = wrap(text, wide, room.measure);
    rows.into_iter()
        .map(move |row| Line::new(tone, format!("  {row}")))
}

/// What open must not leave unsaid: who commands run as, and what still
/// stops a call.
fn open(rows: &[Says], room: Room) -> Vec<Line> {
    let kept = rows
        .iter()
        .find(|says| says.row == Row::Outside && says.now == Now::Refused);
    let first = match kept {
        Some(says) => format!(
            "Commands stay in the sandbox: {} turns off something a free command could do.",
            who(&says.by)
        ),
        None => "Commands run as you, with no sandbox.".to_owned(),
    };
    let still = "Still stopped: what a file turns off, a rule that refuses, and a file tool \
                 in .git, .writfold/ or the KB. A rule that asks does not ask here.";
    let mut out: Vec<Line> = prose(Tone::Warn, &first, room).collect();
    out.extend(prose(Tone::Dim, still, room));
    out
}

/// Every row of the table of `focus`, and what belongs under it.
pub(super) fn table(shown: &ModesShown, focus: Mode, here: Here, room: Room) -> Vec<Line> {
    let rows = shown.modes.iter().find(|(mode, _)| *mode == focus);
    let rows = rows.map_or(&[][..], |(_, rows)| rows.as_slice());
    let allowed = |row: Row| {
        let found = shown.allowed.iter().find(|(of, _)| *of == row);
        found.map_or(0, |(_, count)| *count)
    };
    let mut out = Vec::new();
    for says in rows {
        let count = allowed(says.row);
        let mut by = match &says.source {
            Some(src) if says.by.len() == 1 => {
                format!(
                    "{}:{} ([{}] \"{}\")",
                    src.file, src.line, src.table, src.scope
                )
            }
            _ => who(&says.by).to_owned(),
        };
        if says.now == Now::Asks && count > 0 {
            by.push_str(", you");
        }
        out.push(row(label(says.row), said(says, count), &by, room));
        if says.row == Row::Outside && !shown.never.is_empty() {
            let named: Vec<String> = (shown.never.iter())
                .map(|words| format!("`{}`", crate::decide::escape(words)))
                .collect();
            // All of them, or the first and how many more.
            let more = named.len().saturating_sub(1);
            let first = named.first().cloned().unwrap_or_default();
            let never = vec![
                format!("never {}", named.join(", ")),
                format!("never {first} +{more}"),
                format!("never {} listed", named.len()),
            ];
            out.push(row("", (Tone::Bad, "✗", never), "the project's file", room));
        }
    }
    let mut notes = Vec::new();
    if !mode_within(focus, here.ceiling) {
        let at_most = name(here.ceiling);
        notes.extend(prose(
            Tone::Warn,
            &format!("This session allows at most {at_most}."),
            room,
        ));
    }
    if focus == Mode::Open {
        notes.extend(open(rows, room));
    }
    if shown.work > 0 {
        let text = format!(
            "Work folders added: {}. They count as the work tree.",
            shown.work
        );
        notes.extend(prose(Tone::Dim, &text, room));
    }
    if shown.sites > 0 {
        let text = format!(
            "Sites your file lists, fetched without asking: {}.",
            shown.sites
        );
        notes.extend(prose(Tone::Dim, &text, room));
    }
    if !notes.is_empty() {
        out.push(Line::new(Tone::Plain, ""));
        out.extend(notes);
    }
    out
}
