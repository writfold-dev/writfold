//! What each mode asks and who says so (#1435), as the engine answers it:
//! facts only. A presentation words them and decides nothing.
use writfold_core::native::approval::Mode;
use writfold_core::native::authority::By;

pub use crate::standings::StatementSource;

/// One thing a session may reach for, as a row of `/mode`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Row {
    /// A change in the work tree.
    Change,
    /// A commit the host makes on a local branch.
    Commit,
    /// A command's network.
    Network,
    /// A page of a site the operator's file does not list.
    Web,
    /// Reading a folder beyond the work tree.
    ReadOutside,
    /// Reading a place that may hold a sign-in.
    SignIn,
    /// Writing a folder beyond the work tree.
    WriteOutside,
    Push,
    Publish,
    Delivery,
    /// A command with no sandbox.
    Outside,
    /// `.git`, `.writfold/` and the KB.
    Reserved,
}

impl Row {
    pub const ALL: [Row; 12] = [
        Row::Change,
        Row::Commit,
        Row::Network,
        Row::Web,
        Row::ReadOutside,
        Row::SignIn,
        Row::WriteOutside,
        Row::Push,
        Row::Publish,
        Row::Delivery,
        Row::Outside,
        Row::Reserved,
    ];
}

/// How long one yes lasts, as the box offers it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Lasts {
    /// This call only: it is asked every time.
    Once,
    /// The session, for one command's words.
    Command,
    /// The session, for one site.
    Site,
    /// The session, for one folder.
    Folder,
    /// The session, for one branch.
    Branch,
    /// The session, for every command.
    Session,
}

/// What becomes of it: what `decide` says.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Now {
    Runs,
    Asks,
    Refused,
}

/// One row of one mode.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Says {
    pub row: Row,
    pub now: Now,
    /// Whose statement decided it; both files where both turn it off.
    pub by: Vec<By>,
    pub lasts: Lasts,
    /// The file, line and statement that decided it, when a file spoke (#1354).
    pub source: Option<StatementSource>,
}

/// The answer to one `/mode`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ModesShown {
    /// Each mode and its rows, strictest mode first.
    pub modes: Vec<(Mode, Vec<Says>)>,
    /// How many yeses given in this session still count, per row.
    pub allowed: Vec<(Row, usize)>,
    /// The work folders, which count as the work tree.
    pub work: usize,
    /// The sites the files let `web` fetch without a question.
    pub sites: usize,
    /// The commands a project says never run with no sandbox.
    pub never: Vec<String>,
}

/// What a presentation is told of the mode.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ModeShown {
    pub mode: Mode,
    /// Open is one of Shift+Tab's stops.
    pub cycle: bool,
    /// The loosest mode this sitting may be in.
    pub ceiling: Mode,
    /// In open, commands stay in the sandbox all the same: a file turns off
    /// something a free command could do.
    pub open_kept: bool,
    /// Commands have the network while the mode asks to leave the sandbox:
    /// the operator said yes to it for the session, or their file holds it.
    pub network: bool,
}
