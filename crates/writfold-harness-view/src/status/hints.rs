//! The keys that act in each state, as the status box and `/help` say them.
use super::{Held, Hint, Pressed};
use crate::{
    decide::{Deciding, Enter},
    list,
    picker::Key,
};

const fn hint(pressed: &'static [Pressed], keys: &'static str, does: &'static str) -> Hint {
    Hint {
        pressed,
        keys,
        does,
    }
}

/// Where the whole request is, while a box says its other keys itself.
pub fn whole_request() -> Hint {
    hint(&[Pressed::Output], "^O", "whole request")
}

/// While a selection is held: what drops it.
pub(super) fn drop_it() -> Hint {
    hint(&[Pressed::Close], "ESC", "drop it")
}

/// The keys that act in this state, and only those.
pub fn hints(held: Held) -> Vec<Hint> {
    match held {
        Held::Prompt { working, rows } => {
            let esc = match working {
                true => hint(&[Pressed::Interrupt], "ESC", "stop"),
                false => hint(&[Pressed::Interrupt], "ESC×2", "rewind"),
            };
            let mut out = vec![
                esc,
                hint(&[Pressed::Mode], "S-TAB", "mode"),
                hint(&[Pressed::Output], "^O", "pager"),
            ];
            // Last, so that no key moves when an agent starts.
            out.extend(rows.then(|| hint(&[Pressed::Pick(Key::Down)], "↓", "fleet")));
            out
        }
        Held::List => vec![
            hint(&[Pressed::Pick(Key::Esc)], "ESC", "back"),
            hint(&[Pressed::Pick(Key::Enter)], "ENTER", "open"),
            hint(
                &[Pressed::Pick(Key::Up), Pressed::Pick(Key::Down)],
                "↑↓",
                "move",
            ),
            hint(&[Pressed::Pick(Key::Mail)], "m", "mail"),
            hint(&[Pressed::Pick(Key::Stop)], "x", "stop"),
        ],
        // Any key but `y` keeps the agent; the row names Esc.
        Held::Confirm => vec![
            hint(&[Pressed::Decline, Pressed::Close], "ESC", "keep"),
            hint(&[Pressed::Confirm], "y", "stop"),
        ],
        Held::Mail => vec![
            hint(&[Pressed::Pick(Key::Cancel)], "ESC", "cancel"),
            hint(&[Pressed::Pick(Key::Send)], "ENTER", "send"),
            hint(&[Pressed::Newline], "A-ENTER", "a new line"),
        ],
        Held::Decide(boxed) => decide(boxed),
        Held::Files { folder } => files(folder),
        Held::Paths { working, .. } => paths(working),
        Held::Paste { open } => paste(open),
        Held::Menu | Held::Rewind | Held::Editing | Held::Pager => screens(held),
        Held::Slider { levels } => slider(levels),
        Held::Models { levels } => models(levels),
        Held::Usage => usage(),
        Held::Modes => modes(),
        Held::Plan => plan(),
        Held::Open => vec![
            hint(&[Pressed::Pick(Key::Esc)], "ESC", "back"),
            hint(&[Pressed::Scroll], "↑↓", "scroll"),
            hint(&[Pressed::Pick(Key::Tab)], "TAB", "next agent"),
            hint(&[Pressed::Pick(Key::Jump)], "^T", "next child"),
            hint(&[Pressed::Pick(Key::Mail)], "m", "mail"),
            hint(&[Pressed::Pick(Key::Stop)], "x", "stop"),
        ],
    }
}

/// The keys of a state that `/help` names and the status line does not.
pub fn help_only(held: Held) -> Vec<Hint> {
    let other = hint(&[Pressed::Close], "q", "back");
    if matches!(held, Held::Usage | Held::Modes | Held::Plan) {
        return vec![other];
    }
    if held == Held::Pager {
        return vec![
            hint(&[Pressed::Close], "q, ^O", "back"),
            hint(&[Pressed::Scroll], "j k", "scroll"),
            hint(&[Pressed::JumpPrompt], "[ ], A-↑↓", "prev / next prompt"),
            hint(&[Pressed::Search], "/", "search"),
            hint(&[], "n N", "next / prev match"),
        ];
    }
    if held == (Held::Paste { open: false }) {
        return vec![hint(&[Pressed::Output], "^O", "whole paste")];
    }
    let Held::Prompt { rows, .. } = held else {
        return Vec::new();
    };
    let mut out = vec![
        hint(&[Pressed::Clear], "^C", "clear, twice to exit"),
        hint(&[], "A-↑↓", "prev / next prompt"),
    ];
    out.extend(rows.then(|| hint(&[Pressed::Pick(Key::Jump)], "^T", "child")));
    out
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
        (Enter::Waits, _) => "waits for ↑↓",
        (Enter::No, false) => "sends No",
        (Enter::No, true) => "keeps No",
        (Enter::Yes, false) => "sends Yes",
        (Enter::Yes, true) => "keeps Yes",
        (Enter::Words, false) => "sends No, with these words",
        (Enter::Words, true) => "keeps No, with these words",
        (Enter::Tick, _) => "ticks",
        (Enter::Untick, _) => "unticks",
        (Enter::More, _) => "shows more",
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
        .map(|enter| press("ENTER", entered(enter, boxed.keeps)));
    let esc = match () {
        () if boxed.review => "back, nothing sent",
        () if boxed.question => "dismiss",
        () => "no",
    };
    // `ESC` first, then `ENTER`, then what moves, then the rest.
    let mut out = vec![press("ESC", esc)];
    out.extend(enter);
    if boxed.typing {
        out.push(press("↑", "back to the choices"));
        return out;
    }
    // With several requests the way between them is a mover; with one tab
    // beside the box's own it is one of the rest.
    let first = boxed.tabs == Some(true);
    out.extend(tabs.filter(|_| first));
    out.push(press("↑↓", "move"));
    if boxed.more {
        out.push(press("PGDN", "more"));
    }
    if let Some(ticked) = boxed.space {
        out.push(press("SPACE", if ticked { "untick" } else { "tick" }));
    }
    if boxed.words && boxed.space.is_some() {
        out.push(press("[ ]", "change the words"));
    }
    if let Some(moves) = boxed.yes {
        out.push(press("y", if moves { "to Yes" } else { "yes" }));
    }
    if let Some(showing) = boxed.diff {
        out.push(press("d", if showing { "summary" } else { "the diff" }));
    }
    if boxed.no {
        out.push(press("n", "no"));
    }
    if boxed.back {
        out.push(press("^G", "box or prompt"));
    }
    if boxed.other {
        out.push(press("o", "other"));
    }
    out.extend(tabs.filter(|_| !first));
    out
}

/// The keys of the lists, the editor and the pager.
fn screens(held: Held) -> Vec<Hint> {
    match held {
        Held::Menu => vec![
            hint(&[Pressed::Close], "ESC", "close"),
            hint(&[Pressed::Menu(list::Key::Enter)], "ENTER", "run"),
            hint(
                &[Pressed::Menu(list::Key::Up), Pressed::Menu(list::Key::Down)],
                "↑↓",
                "move",
            ),
            hint(&[Pressed::Complete], "TAB", "complete"),
        ],
        Held::Rewind => vec![
            hint(&[Pressed::Close], "ESC", "close"),
            hint(
                &[Pressed::Menu(list::Key::Enter)],
                "ENTER",
                "edit from there",
            ),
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
                "PGUP PGDN",
                "a page",
            ),
        ],
        Held::Editing => vec![
            hint(&[Pressed::Newline], "A-ENTER", "a new line"),
            hint(
                &[Pressed::Recall],
                "↑",
                "the last prompt, when nothing is typed",
            ),
        ],
        Held::Pager => vec![
            hint(&[Pressed::Close], "ESC", "back"),
            hint(&[Pressed::Scroll], "↑↓", "scroll"),
            hint(&[Pressed::Page], "PGUP PGDN", "a page"),
            hint(&[Pressed::Ends], "g G", "the top, the end"),
        ],
        Held::Prompt { .. }
        | Held::List
        | Held::Open
        | Held::Confirm
        | Held::Mail
        | Held::Decide(_)
        | Held::Files { .. }
        | Held::Paths { .. }
        | Held::Paste { .. }
        | Held::Slider { .. }
        | Held::Models { .. }
        | Held::Usage
        | Held::Modes
        | Held::Plan => Vec::new(),
    }
}

/// The keys of the effort slider, `ESC` first; a model without one has only
/// that.
fn slider(levels: bool) -> Vec<Hint> {
    let mut out = vec![hint(&[Pressed::Close], "ESC", "close")];
    if levels {
        out.push(hint(&[Pressed::Menu(list::Key::Enter)], "ENTER", "set"));
        out.push(hint(&[Pressed::Slide], "←→", "move"));
    }
    out
}

/// The keys at the list of models, `ESC` first; a model without a slider
/// has no effort to move.
fn models(levels: bool) -> Vec<Hint> {
    let mut out = vec![
        hint(&[Pressed::Close], "ESC", "close"),
        hint(&[Pressed::Menu(list::Key::Enter)], "ENTER", "set"),
        hint(
            &[Pressed::Menu(list::Key::Up), Pressed::Menu(list::Key::Down)],
            "↑↓",
            "model",
        ),
    ];
    if levels {
        out.push(hint(&[Pressed::Slide], "←→", "effort"));
    }
    out.push(hint(&[Pressed::Allow], "^S", "subagents"));
    out
}

/// The keys of the `/mode` screen. Its key row shows those that act now.
fn modes() -> Vec<Hint> {
    vec![
        hint(&[Pressed::Close], "ESC", "back"),
        hint(&[Pressed::Scroll], "↑↓", "move"),
        hint(&[Pressed::Choose], "ENTER", "use it"),
        hint(&[Pressed::Page], "PGUP PGDN", "scroll"),
    ]
}

fn usage() -> Vec<Hint> {
    vec![
        hint(&[Pressed::Close], "ESC", "back"),
        hint(&[Pressed::Turn], "←→", "tab"),
        hint(&[Pressed::Scroll], "↑↓", "scroll"),
        hint(&[Pressed::Page], "PGUP PGDN", "a page"),
        hint(&[Pressed::Ends], "g G", "the top, the end"),
        hint(&[], "r", "asks again"),
    ]
}

/// The keys of the `/show-plan` screen.
fn plan() -> Vec<Hint> {
    vec![
        hint(&[Pressed::Close], "ESC", "back"),
        hint(&[Pressed::Menu(list::Key::Enter)], "ENTER", "open"),
        hint(&[Pressed::Scroll], "↑↓", "move"),
        hint(&[], "c", "current"),
        hint(&[], "r", "judge again"),
    ]
}

/// The keys of the file list; Tab says what it does on the row in focus.
fn files(folder: bool) -> Vec<Hint> {
    let tab = if folder { "go in" } else { "complete" };
    vec![
        hint(&[Pressed::Close], "ESC", "close"),
        hint(&[Pressed::Menu(list::Key::Enter)], "ENTER", "pick"),
        hint(
            &[Pressed::Menu(list::Key::Up), Pressed::Menu(list::Key::Down)],
            "↑↓",
            "move",
        ),
        hint(&[Pressed::Complete], "TAB", tab),
    ]
}

/// The keys of a prompt that names picked paths; how many go with it is said
/// in the place for news.
fn paste(open: bool) -> Vec<Hint> {
    if open {
        return vec![
            hint(&[Pressed::Close], "ESC", "fold"),
            hint(&[Pressed::Pick(Key::Tab)], "TAB", "fold"),
        ];
    }
    vec![
        hint(&[Pressed::Close], "ESC", "leave it"),
        hint(&[Pressed::Pick(Key::Tab)], "TAB", "unfold"),
        hint(&[Pressed::Remove], "BACKSPACE", "remove"),
    ]
}

fn paths(working: bool) -> Vec<Hint> {
    let mut out = Vec::new();
    if working {
        out.push(hint(&[Pressed::Interrupt], "ESC", "stop"));
    }
    out.push(hint(&[Pressed::Newline], "A-ENTER", "a new line"));
    out.push(hint(&[Pressed::Clear], "^C", "clear"));
    out
}
