//! Public key/task/move/stage types for the `/login` screen state machine.
use crate::auth::Hidden;

/// A key of the screen's choosing stages.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Key {
    Up,
    Down,
    Enter,
    Esc,
    /// A row by its number, from 1.
    Digit(u8),
    /// `x`: sign out of the row in focus.
    SignOut,
    Yes,
    No,
}

/// One remaining-quota window shown on the post-check screen (#1204).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LeftWindow {
    pub label: String,
    pub left: u8,
    pub resets: Option<String>,
}

/// What the loop is asked to do.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Task {
    /// Check this key at `base`, and store it unless it is refused.
    Key {
        provider: String,
        base: String,
        key: Hidden,
        plan: bool,
    },
    /// Start the sign-in in the browser.
    Browser(String),
    /// The address the operator's browser ended on, pasted.
    Pasted(Hidden),
    /// Give up what is under way.
    Cancel,
    SignOut(String),
    Copy(String),
    /// Open the browser at the address again.
    Open(String),
    /// Open `/model`.
    Models,
    /// Keep the key the provider would not list models for, or store nothing.
    Keep(bool),
}

/// What a key did to the screen.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Move {
    Stay,
    Close,
    Do(Task),
}

/// Where the operator is. `card` and `way` are places in the lists.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Stage {
    List,
    Ways,
    Notice {
        way: usize,
    },
    Place {
        way: usize,
    },
    /// The masked row for a key, and what was said of the last one.
    Key {
        way: usize,
        base: String,
        plan: bool,
        refused: Option<String>,
    },
    Browser {
        link: String,
        url: String,
        opened: bool,
    },
    /// The masked row for the address the browser ended on.
    Paste {
        link: String,
        url: String,
        opened: bool,
    },
    /// Something is under way: what it is.
    Wait(String),
    Works {
        models: Vec<String>,
        windows: Vec<LeftWindow>,
    },
    /// Stored, and not checked: why.
    Silent(String),
    SignOut,
    /// 403: what the provider said, and whether to keep the key.
    Forbidden {
        code: u16,
        said: String,
        base: String,
    },
}
