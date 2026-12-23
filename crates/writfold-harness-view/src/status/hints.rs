//! The keys that act in each state, as the status box and `/help` say them.
use super::{Held, Hint, Pressed};
use crate::{
    decide::{Deciding, Enter},
    list,
    picker::Key,
};
use std::borrow::Cow;

const fn hint(pressed: &'static [Pressed], keys: &'static str, does: &'static str) -> Hint {
    Hint {
        pressed,
        keys,
        does: Cow::Borrowed(does),
    }
}

/// Where the whole request is, while a box says its other keys itself.
pub fn whole_request() -> Hint {
    hint(&[Pressed::Output], "ctrl+o", "the whole request")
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
        Held::Task { running } => task(running),
        Held::Confirm => vec![
            hint(&[Pressed::Confirm], "y", "stop"),
            hint(&[Pressed::Decline], "any other key", "keeps it"),
        ],
        Held::ConfirmTask(id) => vec![
            Hint {
                does: Cow::Owned(format!("stops task {id}")),
                ..hint(&[Pressed::Confirm], "y", "")
            },
            hint(&[Pressed::Decline], "esc", "keeps it"),
        ],
        Held::Output { running } => output(running),
        Held::Mail => vec![
            hint(&[Pressed::Pick(Key::Send)], "enter", "send"),
            hint(
                &[Pressed::Pick(Key::Cancel)],
                "esc",
                "cancel: the draft to main comes back",
            ),
        ],
        Held::Decide(boxed) => decide(boxed),
        Held::Files { folder } => files(folder),
        Held::Paths { count, working } => paths(count, working),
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

/// What Enter does in a box, in words. `keeps`: the answer is kept for
/// Review rather than sent.
fn entered(enter: Enter, keeps: bool) -> &'static str {
    const TICKED: [[&str; 4]; 2] = [
        [
            "sends 1 ticked",
            "sends 2 ticked",
            "sends 3 ticked",
            "sends 4 ticked",
        ],
        [
            "keeps 1 ticked",
            "keeps 2 ticked",
            "keeps 3 ticked",
            "keeps 4 ticked",
        ],
    ];
    match (enter, keeps) {
        (Enter::No, false) => "sends No",
        (Enter::No, true) => "keeps No",
        (Enter::Yes, false) => "sends Yes",
        (Enter::Yes, true) => "keeps Yes",
        (Enter::Words, false) => "sends No, with these words",
        (Enter::Words, true) => "keeps No, with these words",
        (Enter::Tick, _) => "ticks",
        (Enter::Untick, _) => "unticks",
        (Enter::Answer, false) => "sends this answer",
        (Enter::Answer, true) => "keeps this answer",
        (Enter::Ticked(n), keeps) => (TICKED.get(usize::from(keeps)))
            .and_then(|words| words.get(n.saturating_sub(1)))
            .copied()
            .unwrap_or("sends the ticked"),
        (Enter::Submit(1), _) => "sends 1 answer",
        (Enter::Submit(2), _) => "sends 2 answers",
        (Enter::Submit(3), _) => "sends 3 answers",
        (Enter::Submit(_), _) => "sends the answers",
        (Enter::Back, _) => "goes back",
    }
}

/// The keys of a box, as this box has them.
fn decide(boxed: Deciding) -> Vec<Hint> {
    const PRESS: &[Pressed] = &[Pressed::Choose];
    let press = |keys, does| hint(PRESS, keys, does);
    let tabs = boxed.tabs.map(|_| press("←→", "request"));
    let enter = boxed
        .enter
        .map(|enter| press("enter", entered(enter, boxed.keeps)));
    let esc = match () {
        () if boxed.review => "back, nothing sent",
        () if boxed.question => "dismiss",
        () => "no",
    };
    let leave = press("esc", esc);
    if boxed.typing {
        let mut out: Vec<Hint> = enter.into_iter().collect();
        out.extend([press("↑", "back to the choices"), leave]);
        return out;
    }
    let first = boxed.tabs == Some(true);
    let mut out: Vec<Hint> = tabs.clone().filter(|_| first).into_iter().collect();
    out.push(press("↑↓", "move"));
    if let Some(ticked) = boxed.space {
        out.push(press("space", if ticked { "untick" } else { "tick" }));
    }
    if boxed.words && boxed.space.is_some() {
        out.push(press("[ ]", "change the words"));
    }
    out.extend(enter);
    if let Some(moves) = boxed.yes {
        out.push(press("y", if moves { "to Yes" } else { "yes" }));
    }
    if boxed.no {
        out.push(press("n", "no"));
    }
    if boxed.other {
        out.push(press("o", "other"));
    }
    out.push(leave);
    out.extend(tabs.filter(|_| !first));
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
        | Held::Task { .. }
        | Held::Open
        | Held::Confirm
        | Held::ConfirmTask(_)
        | Held::Output { .. }
        | Held::Mail
        | Held::Decide(_)
        | Held::Files { .. }
        | Held::Paths { .. }
        | Held::Usage => Vec::new(),
    }
}

/// The keys of the list with a task in focus: an ended one has no stop.
fn task(running: bool) -> Vec<Hint> {
    let mut out = vec![
        hint(
            &[Pressed::Pick(Key::Up), Pressed::Pick(Key::Down)],
            "↑↓",
            "move",
        ),
        hint(&[Pressed::Pick(Key::Enter)], "enter", "open"),
    ];
    if running {
        out.push(hint(&[Pressed::Pick(Key::Stop)], "x", "stop"));
    }
    out.push(hint(&[Pressed::Pick(Key::Esc)], "esc", "back"));
    out
}

/// The keys of an opened task's output. The way back comes first, so that
/// a narrow row keeps it; the next task goes first. An ended task has no
/// stop.
fn output(running: bool) -> Vec<Hint> {
    let mut out = vec![
        hint(&[Pressed::Pick(Key::Esc)], "esc", "back"),
        hint(&[Pressed::Scroll], "↑↓", "scroll"),
    ];
    if running {
        out.push(hint(&[Pressed::Pick(Key::Stop)], "x", "stop"));
    }
    out.push(hint(&[Pressed::Pick(Key::Tab)], "tab", "next task"));
    out
}

/// The keys of the `/usage` screen. Its key line shows those that act now.
fn usage() -> Vec<Hint> {
    vec![
        hint(&[Pressed::Turn], "← →", "tab"),
        hint(&[Pressed::Scroll], "↑↓", "scroll"),
        hint(&[Pressed::Page], "pgup pgdn", "a page"),
        hint(&[Pressed::Ends], "g G", "the top, the end"),
        hint(&[], "r", "asks again"),
        hint(&[Pressed::Close], "esc or q", "back"),
    ]
}

/// The keys of the file list; Tab says what it does on the row in focus.
fn files(folder: bool) -> Vec<Hint> {
    let tab = if folder { "go in" } else { "complete" };
    vec![
        hint(
            &[Pressed::Menu(list::Key::Up), Pressed::Menu(list::Key::Down)],
            "↑↓",
            "move",
        ),
        hint(&[Pressed::Menu(list::Key::Enter)], "enter", "pick"),
        hint(&[Pressed::Complete], "tab", tab),
        hint(&[Pressed::Close], "esc", "close"),
    ]
}

/// What a prompt with picked paths says: how many go with it, which with no
/// colour is the only sign of them.
fn paths(count: usize, working: bool) -> Vec<Hint> {
    // One prompt names at most eight (`paths::MOST`).
    const GO: [&str; 8] = [
        "1 path goes with it",
        "2 paths go with it",
        "3 paths go with it",
        "4 paths go with it",
        "5 paths go with it",
        "6 paths go with it",
        "7 paths go with it",
        "8 paths go with it",
    ];
    let go = GO.get(count.saturating_sub(1)).copied().unwrap_or("");
    let mut out = vec![hint(&[], "", go)];
    if working {
        out.push(hint(&[Pressed::Interrupt], "esc", "interrupt"));
    }
    out.push(hint(&[Pressed::Newline], "alt+enter", "a new line"));
    out.push(hint(&[Pressed::Clear], "ctrl+c", "clear"));
    out
}
