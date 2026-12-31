//! The place for news (#1380): at the right end of the last row, the first
//! of what applies, in the longest form that fits.
use super::{
    Copying, Picked, Share,
    cells::{self, Columns, Form, Level},
    share::tone,
};
use crate::cells::Room;
use crate::cells::cells as wide;
use crate::{inert::Unseen, line::Tone};
use writfold_harness::event::Mode;

/// How requests are paid for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Pay {
    /// The operator's ChatGPT plan.
    Plan,
    Key,
}

/// The rows of an opened agent's transcript that show.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OpenRows {
    pub from: usize,
    pub end: usize,
    pub total: usize,
    pub following: bool,
}

/// The size of a paste: what its word counts.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Size {
    pub lines: usize,
    pub characters: usize,
}

/// What there is to say besides the fields of the two rows above.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct News {
    /// Ctrl+C was pressed once.
    pub exit: bool,
    pub copy: Option<Copying>,
    /// The paths the prompt names.
    pub paths: usize,
    /// The characters of the last paste that are drawn as text (#1461).
    pub unseen: Unseen,
    /// The last paste folded to one word, of this size.
    pub folded: Option<Size>,
    /// A folded paste was just deleted: its number.
    pub removed: Option<usize>,
    /// A paste matched a secret pattern: `(optional paste number, 1-based line)` (#1468).
    pub secret: Option<(Option<usize>, usize)>,
    /// Cursor position `(line, total_lines)` inside an unfolded paste (#1465).
    pub paste_line: Option<(usize, usize)>,
    /// The main agent's turn owes a step.
    pub owes: bool,
    /// Calls with an intent and no outcome.
    pub uncertain: usize,
    pub opened: Option<OpenRows>,
    pub pay: Option<Pay>,
}

/// One form of an entry: its parts, each in its tone.
pub(super) type Form_ = Vec<(Tone, String)>;

fn one(tone: Tone, text: impl Into<String>) -> Vec<Form_> {
    vec![vec![(tone, text.into())]]
}

fn picked(picked: Picked) -> String {
    match picked.lines {
        0 | 1 => super::plural(picked.characters, "character", "characters"),
        lines => format!("{lines} lines"),
    }
}

/// The forms of a copy's entry; a failure has the whole row instead.
pub(super) fn copied(copy: &Copying) -> Option<Vec<Form_>> {
    Some(match copy {
        Copying::Selecting(text) => one(Tone::Accent, format!("selecting {}", picked(*text))),
        Copying::Copied(text, _) => one(Tone::Good, format!("✓ copied {}", picked(*text))),
        Copying::Sent(text) => one(Tone::Good, format!("✓ sent {}", picked(*text))),
        Copying::Failed(_) => return None,
    })
}

fn owed(owes: bool, uncertain: usize) -> Option<Vec<Form_>> {
    let status = |words: &str| {
        vec![
            (Tone::Warn, words.to_owned()),
            (Tone::Dim, "  /status".to_owned()),
        ]
    };
    let calls = super::plural(uncertain, "uncertain call", "uncertain calls");
    let forms = match (owes, uncertain) {
        (false, 0) => return None,
        (true, 0) => vec![status("! work is owed"), short("! work is owed")],
        (false, n) => vec![
            status(&format!("! {calls}")),
            short(&format!("! {n} uncertain")),
        ],
        (true, n) => vec![
            short(&format!("! work owed, {n} uncertain")),
            short(&format!("! owed, {n} uncertain")),
        ],
    };
    Some(forms)
}

fn short(words: &str) -> Form_ {
    vec![(Tone::Warn, words.to_owned())]
}

/// What a paste brought that is drawn as text, by what it is.
fn hidden(Unseen { control, invisible }: Unseen) -> Vec<Form_> {
    let counted = |count, one, many| super::plural(count, one, many);
    let forms = match (control, invisible) {
        (control, 0) => [
            counted(control, "control character", "control characters"),
            counted(control, "control char", "control chars"),
        ],
        (0, invisible) => [
            counted(invisible, "invisible character", "invisible characters"),
            counted(invisible, "invisible char", "invisible chars"),
        ],
        (control, invisible) => [
            format!("{control} control, {invisible} invisible characters"),
            format!("{control} control, {invisible} invisible"),
        ],
    };
    (forms.into_iter())
        .map(|words| vec![(Tone::Warn, format!("! {words}"))])
        .collect()
}

/// A low share where the right column has no rows for it.
fn low(share: &Share) -> Option<Vec<Form_>> {
    let level = cells::level(share.left);
    (level != Level::Fine).then(|| {
        if super::share::is_child_provider(&share.label) {
            let full = format!("{} {}% left", share.label, share.left);
            let compact = format!("{} {}%", share.label, share.left);
            return vec![vec![(tone(level), full)], vec![(tone(level), compact)]];
        }
        let label = super::share::short_label(&share.label);
        let left = format!("! {label} {}%", share.left);
        let alone = share.instead.as_ref().filter(|_| share.alone);
        (alone.map(|words| format!("! {words}")).into_iter())
            .chain([left])
            .map(|words| vec![(tone(level), words)])
            .collect()
    })
}

fn rows(shown: OpenRows) -> Vec<Form_> {
    let OpenRows {
        from,
        end,
        total,
        following,
    } = shown;
    let follow = if following { ", following" } else { "" };
    let part = format!("{from}–{end} of {total}");
    vec![
        vec![(Tone::Dim, format!("rows {part}{follow}"))],
        vec![(Tone::Dim, part)],
    ]
}

/// What the narrow forms show of a mode that the middle column cannot.
fn unsaid((mode, network, kept): (Mode, bool, bool), columns: Columns) -> Option<Vec<Form_>> {
    if !matches!(columns.form, Form::Two | Form::One | Form::Row) {
        return None;
    }
    match mode {
        Mode::Open => Some(one(Tone::Warn, super::mode::open_short(kept))),
        Mode::Flow if network => Some(one(Tone::Plain, "network on")),
        Mode::Confirm | Mode::Auto | Mode::Flow => None,
    }
}

/// What the rest of the line holds that the place for news may have to say.
pub(super) struct Besides<'a> {
    pub mode: Mode,
    pub network: bool,
    pub open_kept: bool,
    pub shares: [Option<&'a Share>; 2],
    pub presence: Option<&'a super::StatusWord>,
}

/// The entry that stands, as its parts; empty where nothing applies.
pub(super) fn entry(news: &News, besides: &Besides, columns: Columns, room: Room) -> Form_ {
    let exit = news.exit.then(|| {
        vec![vec![
            (Tone::Plain, "^C".to_owned()),
            (Tone::Dim, " again to exit".to_owned()),
        ]]
    });
    let unseen = news.unseen.any().then(|| hidden(news.unseen));
    let secret = news.secret.map(|(number, line)| {
        let who = match number {
            Some(n) => format!("paste {n}"),
            None => "paste".to_owned(),
        };
        vec![
            vec![(
                Tone::Warn,
                format!("{who} may hold a secret (line {line}) · it is sent as it is"),
            )],
            vec![(Tone::Warn, format!("{who} may hold a secret (line {line})"))],
            vec![(Tone::Warn, format!("! {who} secret (line {line})"))],
            vec![(Tone::Warn, format!("! secret (line {line})"))],
            vec![(Tone::Warn, "! may hold a secret".to_owned())],
        ]
    });
    let paste_line = news
        .paste_line
        .map(|(line, total)| one(Tone::Dim, format!("line {line} of {total}")));
    let folded = news.folded.map(|size| {
        let counted = match size.lines {
            0 | 1 => super::plural(size.characters, "character", "characters"),
            lines => format!("{lines} lines"),
        };
        let said = (Tone::Good, format!("✓ pasted {counted}"));
        let how = (Tone::Dim, "  ← then TAB to see it".to_owned());
        vec![vec![said.clone(), how], vec![said]]
    });
    let removed = news.removed.map(|number| {
        let said = (Tone::Plain, format!("removed paste {number}"));
        let how = (Tone::Dim, "  ^Y undoes".to_owned());
        vec![vec![said.clone(), how], vec![said]]
    });
    let paths = (news.paths > 0).then(|| {
        let words = match news.paths {
            1 => "1 path goes with it".to_owned(),
            n => format!("{n} paths go with it"),
        };
        one(Tone::Host, words)
    });
    let shares = || {
        let narrow = !columns.shares();
        let [plan, context] = besides.shares.map(|share| share.filter(|_| narrow));
        plan.and_then(low).or_else(|| context.and_then(low))
    };
    let pay = || {
        news.pay.map(|pay| match pay {
            Pay::Plan => vec![
                vec![(Tone::Dim, "Using ChatGPT plan".to_owned())],
                vec![(Tone::Dim, "ChatGPT plan".to_owned())],
            ],
            Pay::Key => one(Tone::Dim, "API key"),
        })
    };
    let forms = exit
        .or_else(|| news.copy.as_ref().and_then(copied))
        .or(secret)
        .or(unseen)
        .or(removed)
        .or(folded)
        .or(paste_line)
        .or(paths)
        .or_else(|| owed(news.owes, news.uncertain))
        .or_else(shares)
        .or_else(|| besides.presence.map(super::presence::news_forms))
        .or_else(|| unsaid((besides.mode, besides.network, besides.open_kept), columns))
        .or_else(|| news.opened.map(rows))
        .or_else(pay)
        .unwrap_or_default();
    longest(forms, columns, room)
}

/// The first of `forms` that fits the place for news.
pub(super) fn longest(forms: Vec<Form_>, columns: Columns, room: Room) -> Form_ {
    let fits = |form: &Form_| {
        let cells = form.iter().map(|(_, text)| wide(text, room.measure));
        cells.fold(0, usize::saturating_add) <= columns.news()
    };
    let at = forms.iter().position(fits);
    let at = at.unwrap_or(forms.len().saturating_sub(1));
    forms.into_iter().nth(at).unwrap_or_default()
}
