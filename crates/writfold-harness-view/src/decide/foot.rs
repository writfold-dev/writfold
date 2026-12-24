//! The box's last row: the keys that act now, and what Enter does.
use super::{Box, Draft, Tab, draft::Row, draft::careful, draft::grant, draft::rows};
use crate::{
    layout::Room,
    line::{Line, Tone},
    scene::AskRow,
    status::{self, Held},
};

/// What Enter does where the focus is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Enter {
    No,
    Yes,
    Words,
    Tick,
    Untick,
    Answer,
    /// Send or keep this many ticked options.
    Ticked(usize),
    /// Show the next rows of the command: its Yes waits for them.
    More,
    /// Send this many kept answers.
    Submit(usize),
    Back,
}

/// What a box's keys do, for its last row and for `/help`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Deciding {
    /// More than one tab: the arrows move between them. `true` when the
    /// hint leads the row, as in a box that keeps answers.
    pub tabs: Option<bool>,
    pub question: bool,
    pub review: bool,
    /// The focused row is ticked with Space: whether it is ticked now.
    pub space: Option<bool>,
    /// "This command" is offered: `[` and `]` change its words.
    pub words: bool,
    /// Letters and digits are text.
    pub typing: bool,
    /// Enter keeps the answer rather than sending it.
    pub keeps: bool,
    pub enter: Option<Enter>,
    /// `y` acts: `Some(true)` when it only moves to Yes.
    pub yes: Option<bool>,
    /// A permission: `n` says no.
    pub no: bool,
    /// `o` goes to the typed words.
    pub other: bool,
    /// Rows of the command are not read: `PgDn` shows them.
    pub more: bool,
}

impl Deciding {
    /// Every key a box can have, for `/help`.
    pub const ALL: Self = Self {
        tabs: Some(true),
        question: false,
        review: false,
        space: Some(false),
        words: true,
        typing: false,
        keeps: false,
        enter: Some(Enter::No),
        yes: Some(false),
        no: true,
        other: true,
        more: true,
    };
}

fn question_enter(draft: &Draft, ask: &AskRow) -> Option<Enter> {
    let many = ask.question.as_ref().is_some_and(|q| q.many);
    match draft.row(ask)? {
        Row::Say => (!draft.typed.trim().is_empty()).then_some(Enter::Answer),
        Row::Option(_) if many => {
            (!draft.picked.is_empty()).then_some(Enter::Ticked(draft.picked.len()))
        }
        Row::Option(0) if grant(ask) => Some(Enter::Yes),
        Row::Option(_) if grant(ask) => Some(Enter::No),
        Row::Option(_) => Some(Enter::Answer),
        Row::Yes | Row::No | Row::Wider | Row::Folders => None,
    }
}

fn permission_enter(draft: &Draft, ask: &AskRow) -> Option<Enter> {
    match draft.row(ask)? {
        Row::Yes if draft.seen_end => Some(Enter::Yes),
        Row::Yes => Some(Enter::More),
        Row::No => Some(Enter::No),
        Row::Say => Some(if draft.typed.trim().is_empty() {
            Enter::No
        } else {
            Enter::Words
        }),
        Row::Wider if draft.ticked => Some(Enter::Untick),
        Row::Wider => Some(Enter::Tick),
        Row::Folders if draft.folders => Some(Enter::Untick),
        Row::Folders => Some(Enter::Tick),
        Row::Option(_) => None,
    }
}

impl Box {
    /// What the keys do now.
    pub fn deciding(&self, asks: &[AskRow]) -> Deciding {
        let several = self.drafts.len() > 1 || self.keeping;
        let base = Deciding {
            tabs: several.then_some(self.keeping),
            keeps: self.keeping,
            space: None,
            words: false,
            typing: false,
            question: false,
            review: self.open == Tab::Review,
            enter: None,
            yes: None,
            no: false,
            other: false,
            more: false,
        };
        if self.open == Tab::Review {
            let ready = self.drafts.iter().filter(|d| d.kept.is_some()).count();
            let enter = if self.review_focus == 1 {
                Some(Enter::Back)
            } else {
                (ready > 0 && self.review_read()).then_some(Enter::Submit(ready))
            };
            return Deciding { enter, ..base };
        }
        let (Some(draft), Some(ask)) = (self.draft(), self.asked(asks)) else {
            return base;
        };
        let row = draft.row(ask);
        let typing = draft.typing(ask);
        if grant(ask) {
            return Deciding {
                enter: question_enter(draft, ask),
                yes: (row != Some(Row::Option(0))).then_some(true),
                no: true,
                ..base
            };
        }
        if let Some(question) = &ask.question {
            let space = match row {
                Some(Row::Option(at)) if question.many => Some(draft.picked.contains(&at)),
                _ => None,
            };
            return Deciding {
                question: true,
                typing,
                space,
                enter: question_enter(draft, ask),
                other: question.typed && !typing,
                ..base
            };
        }
        let all = rows(ask);
        Deciding {
            typing,
            space: match row {
                Some(Row::Wider) => Some(draft.ticked),
                Some(Row::Folders) => Some(draft.folders),
                Some(Row::Option(_) | Row::Yes | Row::No | Row::Say) | None => None,
            },
            words: all.contains(&Row::Wider),
            enter: permission_enter(draft, ask),
            yes: draft.seen_end.then_some(self.held || careful(ask)),
            no: true,
            other: !typing,
            more: !draft.seen_end,
            ..base
        }
    }
}

/// The last row: `╰─ ` and as many whole hints as fit.
pub(super) fn row(boxed: &Box, asks: &[AskRow], room: Room) -> Line {
    let mut line = Line::new(Tone::Faint, "╰─ ");
    if !boxed.armed() {
        line.push(Tone::Dim, "keys go to the prompt until you pause");
        return crate::layout::fit_line(line, room);
    }
    let hints = status::hints(Held::Decide(boxed.deciding(asks)));
    let mut used: usize = line.text.chars().map(room.measure).sum();
    for (index, hint) in hints.iter().enumerate() {
        // A terminal without UTF-8 has no one cell for the two arrows.
        let mut text = hint.text();
        if (room.measure)('→') > 1 {
            text = text.replace("←→", "left/right");
        }
        let gap = if index > 0 { 3 } else { 0 };
        // A hint is a few cells, so nothing saturates.
        let need = (text.chars().map(room.measure).sum::<usize>()).saturating_add(gap);
        if used.saturating_add(need) > room.width {
            break;
        }
        if index > 0 {
            line.push(Tone::Dim, " · ");
        }
        line.push(Tone::Dim, &text);
        used = used.saturating_add(need);
    }
    line
}
