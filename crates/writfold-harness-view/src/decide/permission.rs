//! A permission's tab: who asks, the whole command, what it reaches, why,
//! then Yes, No, Other, and apart from them what is wider than this call.
use super::{
    Box, Draft,
    draft::{Row, offers_folders, offers_keep_folders, wider},
    facts,
    paint::Page,
    proposal,
    text::{self, CommandRow},
};
use crate::cells::Room;
use crate::{
    line::{Fill, Line, Tone},
    scene::AskRow,
};
use writfold_harness::id::AgentId;

/// The cells a command keeps for `$ ` or its mark.
const LEAD: usize = 2;

/// What the box says is asked.
fn question_of_kind(ask: &AskRow) -> String {
    if ask.detail.owed.is_some() {
        return format!(
            "wants to {}: this step is owed and was refused twice",
            ask.tool
        );
    }
    if ask.detail.network {
        return "wants the network for this session".to_owned();
    }
    match ask.detail.does.as_str() {
        "" => "wants to change the work tree".to_owned(),
        does => format!("wants to {does}"),
    }
}

/// The command's rows in this room.
fn rows(ask: &AskRow, room: Room) -> Vec<CommandRow> {
    let width = Page::new(room).width(LEAD);
    text::asked_rows(ask, width, room.measure)
}

/// How many rows the command takes in this room.
pub(super) fn total_rows(ask: &AskRow, draft: Option<&Draft>, room: Room) -> usize {
    if ask.detail.proposal().is_some()
        && let Some(d) = draft
    {
        return proposal::total_rows(d, &ask.detail.change, room);
    }
    rows(ask, room).len()
}

fn title(ask: &AskRow, who: &str, main: bool, page: &mut Page) {
    if let Some(sp) = ask.send_provider() {
        let text = format!(
            "Send content of this project to {}? {who} wants to run {} there.",
            text::escape(&sp.name),
            text::escape(&sp.child)
        );
        let width = page.width(0);
        for row in facts::words(&text, width, page.room.measure) {
            page.row(&[(Tone::Strong, &row)]);
        }
        return;
    }
    let tone = if main { Tone::Strong } else { Tone::Amber };
    let text = format!("{who} {}", question_of_kind(ask));
    let width = page.width(0);
    for (index, row) in facts::words(&text, width, page.room.measure)
        .into_iter()
        .enumerate()
    {
        match row.strip_prefix(who).filter(|_| index == 0) {
            Some(rest) => page.row(&[(tone, who), (Tone::Strong, rest)]),
            None => page.row(&[(Tone::Strong, &row)]),
        }
    }
}

fn command(draft: &Draft, ask: &AskRow, page: &mut Page) {
    let all = rows(ask, page.room);
    let shell = ask.detail.change.is_empty() && ask.detail.commit.is_none() && !ask.names_a_file();
    let window = draft.window;
    let shown = all.iter().enumerate().skip(draft.scroll).take(window);
    let rail = page.rail();
    let danger = rail == Tone::Bad;
    let mut drawn = Vec::new();
    for (index, row) in shown {
        let (tone, lead) = match row {
            _ if row.wrapped => (Tone::Faint, "┆ "),
            _ if shell && index == 0 => (Tone::Dim, "$ "),
            _ => (Tone::Faint, "  "),
        };
        let mut line = Line::new(rail, "│  ");
        line.push(tone, lead);
        line.push(Tone::Strong, &row.text);
        if row.fill != Fill::None {
            line = line.filled(row.fill);
        } else if danger {
            line = line.filled(Fill::Band);
        }
        drawn.push(line);
    }
    ask.colour.apply(&mut drawn);
    for line in drawn {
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

/// `[N] LABEL  ` as parts of a choice row.
fn numbered(at: usize, label: &str) -> (String, String) {
    (
        format!("[{}] ", at.saturating_add(1)),
        format!("{label:<7}"),
    )
}

/// The typed words of Other, wrapped under their column.
fn other(draft: &Draft, ask: &AskRow, on: bool, page: &mut Page) {
    let (number, label) = numbered(2, "OTHER");
    if !on && draft.typed.is_empty() {
        let head = [(Tone::Dim, number.as_str()), (Tone::Strong, label.as_str())];
        let says = match (ask.detail.network, ask.send_provider().is_some()) {
            (true, _) => "keep it off, and say what to do instead",
            (_, true) => "do not send it, and say what to do instead",
            (false, false) => "do not run it, and say what to do instead",
        };
        page.choice_text(2, on, &head, (Tone::Dim, says));
        return;
    }
    let width = page.width(14);
    let mut typed = text::command_rows(&draft.typed, width, page.room.measure);
    if on && let Some(last) = typed.last_mut() {
        last.push('█');
    }
    for (index, row) in typed.iter().enumerate() {
        if index == 0 {
            page.choice(
                2,
                on,
                &[
                    (Tone::Dim, &number),
                    (Tone::Strong, &label),
                    (Tone::Plain, row),
                ],
            );
        } else {
            page.row(&[(Tone::Plain, "             "), (Tone::Plain, row)]);
        }
    }
    let said = "the call does not run; the agent gets these words";
    for row in facts::words(said, page.width(13), page.room.measure) {
        page.row(&[(Tone::Dim, "             "), (Tone::Dim, &row)]);
    }
}

fn choices(draft: &Draft, ask: &AskRow, page: &mut Page) {
    let focused = draft.row(ask);
    let (number, label) = numbered(0, "YES");
    let can = if draft.seen_end {
        Tone::Good
    } else {
        Tone::Warn
    };
    let yes = [(Tone::Dim, number.as_str()), (can, label.as_str())];
    let on = focused == Some(Row::Yes);
    let ticked = draft.grants(ask);
    let (once, grant) = (
        "run this call, ",
        format!("and grant the {ticked} ticked below until the session ends"),
    );
    // The cells of short texts: nothing here saturates.
    let both = page.cells(once).saturating_add(page.cells(&grant));
    if !draft.seen_end {
        // Why Yes is off, and the key that goes on (#1309).
        let next = draft.unshown().min(draft.window);
        let says = format!(
            "after the last row · PgDn shows {next} more of {}",
            draft.total
        );
        page.choice_text(0, on, &yes, (Tone::Warn, &says));
    } else if ask.detail.network && ticked == 0 {
        let says = "switch the network on for this session";
        page.choice_text(0, on, &yes, (Tone::Warn, says));
    } else if ask.send_provider().is_some() && ticked == 0 {
        page.choice_text(0, on, &yes, (Tone::Dim, "for this session"));
    } else if ask.send_provider().is_some() {
        page.choice_text(
            0,
            on,
            &yes,
            (Tone::Warn, "for this session and this project"),
        );
    } else if ticked == 0 {
        page.choice_text(0, on, &yes, (Tone::Dim, "run this call, once"));
    } else if both
        <= page.width((page.cells(&number).saturating_add(page.cells(&label))).saturating_add(2))
    {
        let [a, b] = yes;
        page.choice(0, on, &[a, b, (Tone::Dim, once), (Tone::Warn, &grant)]);
    } else {
        page.choice_text(0, on, &yes, (Tone::Warn, &format!("{once}{grant}")));
    }
    let (number, label) = numbered(1, "NO");
    let on = focused == Some(Row::No);
    let says = if on { Tone::Plain } else { Tone::Dim };
    let no = [(Tone::Dim, number.as_str()), (Tone::Bad, label.as_str())];
    let refused = match (ask.detail.network, ask.send_provider().is_some()) {
        (true, _) => "keep it off; this call does not run",
        (_, true) => "do not send it",
        (false, false) => "do not run it",
    };
    page.choice_text(1, on, &no, (says, refused));
    other(draft, ask, focused == Some(Row::Say), page);
    wider_choices(draft, ask, focused, page);
}

fn wider_choices(draft: &Draft, ask: &AskRow, focused: Option<Row>, page: &mut Page) {
    let branch = ask.detail.commit.as_ref().and_then(|c| c.branch.as_ref());
    if !wider(ask) && !offers_folders(ask) && branch.is_none() {
        return;
    }
    page.gap();
    heading(page);
    let mut at = 3;
    if let Some(branch) = branch {
        let covers = format!("commits on {}", text::escape(branch));
        checkbox(
            (at, draft.ticked, focused == Some(Row::Wider)),
            ("This branch  ", &covers),
            page,
        );
        at = at.saturating_add(1);
    }
    if let Some(site) = ask.site() {
        let covers = format!("{}, any page of it", text::escape(site));
        checkbox(
            (at, draft.ticked, focused == Some(Row::Wider)),
            ("This site  ", &covers),
            page,
        );
        at = at.saturating_add(1);
    } else if wider(ask) {
        let covers = command_covers(draft, ask);
        checkbox(
            (at, draft.ticked, focused == Some(Row::Wider)),
            ("This command  ", &covers),
            page,
        );
        at = at.saturating_add(1);
    }
    if offers_folders(ask) {
        folders_box(draft, ask, at, page);
        at = at.saturating_add(1);
    }
    if offers_keep_folders(ask) {
        checkbox(
            (at, draft.keep_folders, focused == Some(Row::KeepFolders)),
            (
                "Keep for sessions started in this folder  ",
                "written into your harness.toml",
            ),
            page,
        );
    }
}

/// What a tick of "This command" would cover.
fn command_covers(draft: &Draft, ask: &AskRow) -> String {
    // The command is shown whole above: it is not said again.
    if ask.detail.exact {
        return "this exact line, not its files; no box again".to_owned();
    }
    let words = draft.prefix(ask);
    // Beside folders, the words cover only the rest of what is asked.
    let reach = if ask.detail.offered.is_empty() && ask.detail.shown.is_empty() {
        "with the same reach"
    } else {
        "for the network"
    };
    format!("starts with `{words}`, {reach}")
}

/// The box that keeps folders: shown read-only, or to work in (#1293).
fn folders_box(draft: &Draft, ask: &AskRow, at: usize, page: &mut Page) {
    let on = draft.row(ask) == Some(Row::Folders);
    let listed = |paths: &[String]| {
        let paths: Vec<String> = paths.iter().map(|path| text::escape(path)).collect();
        paths.join(" ")
    };
    let (folders, work) = (&ask.detail.offered, &ask.detail.work);
    let shows = format!("show read-only: {}", listed(folders));
    let (name, covers) = if let Some(site) = ask.site() {
        let keeps = "written into ~/.config/writfold/harness.toml for later sessions too";
        (
            "Keep this site  ",
            format!("{}, {keeps}", text::escape(site)),
        )
    } else if let Some(sp) = ask.send_provider() {
        (
            "This project  ",
            format!(
                "children may use {} here from now on",
                text::escape(&sp.name)
            ),
        )
    } else if let Some(model) = ask.model() {
        let keeps = "written into ~/.config/writfold/harness.toml";
        (
            "Keep this model  ",
            format!("{}, {keeps}", text::escape(model)),
        )
    } else if work.is_empty() {
        ("These folders  ", shows)
    } else if folders.is_empty() {
        ("Work in this folder  ", listed(work))
    } else {
        (
            "Work in this folder  ",
            format!("{} · {shows}", listed(work)),
        )
    };
    checkbox((at, draft.folders, on), (name, &covers), page);
}

fn checkbox((at, ticked, on): (usize, bool, bool), (name, covers): (&str, &str), page: &mut Page) {
    let (tone, mark) = if ticked {
        (Tone::Accent, "[x] ")
    } else {
        (Tone::Dim, "[ ] ")
    };
    let says = if on { Tone::Plain } else { Tone::Dim };
    let number = format!("[{}] ", at.saturating_add(1));
    let head = [
        (Tone::Dim, number.as_str()),
        (tone, mark),
        (Tone::Strong, name),
    ];
    page.choice_text(at, on, &head, (says, covers));
}

/// What sets the wider grants apart from Yes, No and Other.
fn heading(page: &mut Page) {
    let (title, until) = (
        "Wider than this call",
        "until the session ends · sent only with Yes",
    );
    let whole = format!("{title} · {until}");
    if page.cells(&whole) <= page.width(0) {
        page.row(&[(Tone::Warn, title), (Tone::Dim, " · "), (Tone::Dim, until)]);
        return;
    }
    page.row(&[(Tone::Warn, title)]);
    for row in facts::words(until, page.width(0), page.room.measure) {
        page.row(&[(Tone::Dim, &row)]);
    }
}

pub(super) fn lines(boxed: &Box, ask: &AskRow, name: &dyn Fn(AgentId) -> String, page: &mut Page) {
    let Some(draft) = boxed.draft() else {
        return;
    };
    if let Some(prop) = ask.detail.proposal() {
        proposal::lines(draft, prop, &ask.detail.change, draft.row(ask), page);
        return;
    }
    let room = page.room;
    let rail = page.rail();
    let who = if ask.address.is_empty() {
        name(ask.agent)
    } else {
        ask.address.clone()
    };
    title(ask, &who, ask.agent == AgentId::MAIN, page);
    command(draft, ask, page);
    for line in facts::lines(ask, room, rail) {
        page.push(line);
    }
    page.divider();
    choices(draft, ask, page);
}
