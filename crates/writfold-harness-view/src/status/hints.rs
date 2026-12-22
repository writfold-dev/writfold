//! The keys that act in each state, as the status box and `/help` say them.
use super::{Held, Hint, Pressed};
use crate::{decide::Deciding, list, picker::Key};

const fn hint(pressed: &'static [Pressed], keys: &'static str, does: &'static str) -> Hint {
    Hint {
        pressed,
        keys,
        does,
    }
}

/// The keys that act in this state, and only those.
pub fn hints(held: Held) -> Vec<Hint> {
    match held {
        Held::Prompt { working, rows } => {
            let mut out = Vec::new();
            if rows {
                out.push(hint(&[Pressed::Pick(Key::Down)], "↓", "agents"));
                out.push(hint(&[Pressed::Pick(Key::Jump)], "ctrl+t", "child"));
            }
            if working {
                out.push(hint(&[Pressed::Interrupt], "esc", "interrupt"));
            } else {
                out.push(hint(&[Pressed::Interrupt], "esc esc", "rewind"));
            }
            out.push(hint(&[Pressed::Output], "ctrl+o", "output"));
            out.push(hint(&[Pressed::Clear], "ctrl+c", "clear, twice to exit"));
            out.push(hint(&[Pressed::Mode], "shift+tab", "mode"));
            out
        }
        Held::List => vec![
            hint(
                &[Pressed::Pick(Key::Up), Pressed::Pick(Key::Down)],
                "↑↓",
                "move",
            ),
            hint(&[Pressed::Pick(Key::Enter)], "enter", "open"),
            hint(&[Pressed::Pick(Key::Mail)], "m", "mail"),
            hint(&[Pressed::Pick(Key::Stop)], "x", "stop"),
            hint(&[Pressed::Pick(Key::Esc)], "esc", "back"),
        ],
        Held::Confirm => vec![
            hint(&[Pressed::Confirm], "y", "stop"),
            hint(&[Pressed::Decline], "any other key", "keeps it"),
        ],
        Held::Mail => vec![
            hint(&[Pressed::Pick(Key::Send)], "enter", "send"),
            hint(
                &[Pressed::Pick(Key::Cancel)],
                "esc",
                "cancel: the draft to main comes back",
            ),
        ],
        Held::Decide(boxed) => decide(boxed),
        Held::Menu | Held::Rewind | Held::Editing | Held::Pager => screens(held),
        Held::Usage => usage(),
        Held::Open => vec![
            hint(&[Pressed::Scroll], "↑↓", "scroll"),
            hint(&[Pressed::Pick(Key::Tab)], "tab", "next agent"),
            hint(&[Pressed::Pick(Key::Jump)], "ctrl+t", "next child"),
            hint(&[Pressed::Pick(Key::Mail)], "m", "mail"),
            hint(&[Pressed::Pick(Key::Stop)], "x", "stop"),
            hint(&[Pressed::Pick(Key::Esc)], "esc", "back"),
        ],
    }
}

/// The keys of a box, as this box has them.
fn decide(boxed: Deciding) -> Vec<Hint> {
    const PRESS: &[Pressed] = &[Pressed::Choose];
    let leave = hint(PRESS, "esc", if boxed.question { "dismiss" } else { "no" });
    if boxed.typing {
        return vec![
            hint(PRESS, "enter", "send"),
            hint(PRESS, "↑", "back"),
            leave,
        ];
    }
    let digits = match boxed.rows {
        0 | 1 => "1",
        2 => "1-2",
        3 => "1-3",
        4 => "1-4",
        5 => "1-5",
        6 => "1-6",
        7 => "1-7",
        8 => "1-8",
        _ => "1-9",
    };
    let mut out = vec![
        hint(PRESS, "↑↓", "move"),
        hint(PRESS, "enter", "confirm"),
        hint(PRESS, digits, "choose"),
    ];
    if boxed.words {
        out.push(hint(PRESS, "[", "fewer"));
        out.push(hint(PRESS, "]", "more words"));
    }
    if !boxed.question {
        out.push(hint(PRESS, "y", "yes"));
        out.push(hint(PRESS, "n", "no"));
    }
    out.push(leave);
    out
}

/// The keys of the lists, the editor and the pager.
fn screens(held: Held) -> Vec<Hint> {
    match held {
        Held::Menu => vec![
            hint(
                &[Pressed::Menu(list::Key::Up), Pressed::Menu(list::Key::Down)],
                "↑↓",
                "move",
            ),
            hint(&[Pressed::Menu(list::Key::Enter)], "enter", "run"),
            hint(&[Pressed::Complete], "tab", "complete"),
            hint(&[Pressed::Close], "esc", "close"),
        ],
        Held::Rewind => vec![
            hint(
                &[Pressed::Menu(list::Key::Up), Pressed::Menu(list::Key::Down)],
                "↑↓",
                "move",
            ),
            hint(
                &[
                    Pressed::Menu(list::Key::PageUp),
                    Pressed::Menu(list::Key::PageDown),
                ],
                "pgup pgdn",
                "a page",
            ),
            hint(
                &[Pressed::Menu(list::Key::Enter)],
                "enter",
                "edit from there",
            ),
            hint(&[Pressed::Close], "esc", "close"),
        ],
        Held::Editing => vec![
            hint(&[Pressed::Newline], "alt+enter", "a new line"),
            hint(
                &[Pressed::Recall],
                "↑",
                "the last prompt, when nothing is typed",
            ),
        ],
        Held::Pager => vec![
            hint(&[Pressed::Close], "esc, q or ctrl+o", "closes"),
            hint(&[Pressed::Scroll], "↑↓ j k", "scroll"),
            hint(&[Pressed::Page], "pgup pgdn", "a page"),
            hint(&[Pressed::Ends], "g G", "the top, the end"),
        ],
        Held::Prompt { .. }
        | Held::List
        | Held::Open
        | Held::Confirm
        | Held::Mail
        | Held::Decide(_)
        | Held::Usage => Vec::new(),
    }
}

/// The keys of the `/usage` screen. Its key line shows those that act now.
fn usage() -> Vec<Hint> {
    vec![
        hint(&[Pressed::Turn], "← →", "tab"),
        hint(&[Pressed::Scroll], "↑↓", "scroll"),
        hint(&[Pressed::Page], "pgup pgdn", "a page"),
        hint(&[Pressed::Ends], "g G", "the top, the end"),
        hint(&[Pressed::Close], "esc or q", "back"),
    ]
}
