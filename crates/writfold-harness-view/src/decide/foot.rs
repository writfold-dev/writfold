//! The box's last row: the keys that act now, and what Enter does.
use super::{Box, Draft, Tab, draft::Row, draft::careful, draft::grant, draft::wider};
use crate::cells::Room;
use crate::{
    line::{Line, Tone},
    scene::AskRow,
    status::{self, Held},
};

/// What Enter does where the focus is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Enter {
    /// Letters were typed that are no keys: an arrow or a box key comes
    /// first (#1608).
    Waits,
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
    /// Script-proposed change box: `Some(showing_diff)` toggles `d` (#1865).
    pub diff: Option<bool>,
    /// Name `ctrl+g`, for `/help`: a box names it while it waits, and once a
    /// letter was dropped.
    pub back: bool,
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
        diff: None,
        back: true,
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
        Row::Yes | Row::No | Row::Wider | Row::Folders | Row::KeepFolders => None,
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
        Row::KeepFolders if draft.keep_folders => Some(Enter::Untick),
        Row::KeepFolders => Some(Enter::Tick),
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
            diff: None,
            back: false,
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
        Deciding {
            typing,
            space: match row {
                Some(Row::Wider) => Some(draft.ticked),
                Some(Row::Folders) => Some(draft.folders),
                Some(Row::KeepFolders) => Some(draft.keep_folders),
                Some(Row::Option(_) | Row::Yes | Row::No | Row::Say) | None => None,
            },
            words: wider(ask) && !ask.detail.exact,
            enter: permission_enter(draft, ask),
            yes: draft.seen_end.then_some(self.held || careful(ask)),
            no: true,
            other: !typing,
            more: !draft.seen_end,
            diff: ask.detail.proposal().is_some().then_some(draft.show_diff),
            ..base
        }
    }
}

/// The last row: `└─ ` and as many whole keys as fit, `esc` first.
pub(super) fn row(boxed: &Box, asks: &[AskRow], room: Room) -> Line {
    if !boxed.armed() {
        return crate::keyboard::row(room);
    }
    if boxed.dropped > 0 {
        let letters = match boxed.dropped {
            1 => "1 letter dropped".to_owned(),
            many => format!("{many} letters dropped"),
        };
        let mut line = Line::new(Tone::Faint, "└─ ");
        line.push(Tone::Warn, "^G to the prompt");
        line.push(Tone::Dim, &format!(" · the box has the keys · {letters}"));
        return crate::cells::fit_line(line, room);
    }
    let mut keys = boxed.deciding(asks);
    if boxed.stray {
        keys.enter = keys.enter.map(|_| Enter::Waits);
    }
    status::box_row(&status::hints(Held::Decide(keys)), room)
}
