//! What proceeds, what asks, and what an operator's answer can do (#544,
//! `proofs/Calculus/Approval.lean`, `docs/rfcs/2026-12-18-operator-decisions.md`).
//! Nothing here is wired yet: the host reads a call's effects, the mode and
//! the project file, and these kernels decide.
//!
//! Laws (each a theorem in `Calculus.Approval`, linked by `*_implements`):
//! - `off_stays_off`, `ask_stays_ask`: what a file says is off stays off in
//!   every mode, and what it says asks is asked in every mode but open.
//! - `auto_is_standing`: in auto mode an effect inside the sandbox keeps the
//!   standing a file declares.
//! - `mode_monotone`: what passes in one mode passes in every looser one.
//! - `confirm_asks_commit`: confirm mode asks about a commit.
//! - `flow_holds_only_contained`: flow differs from auto only for a change
//!   and a commit.
//! - `network_needs_operator`: in no mode but open is anything further held
//!   unless a file says so.
//! - `outside_always_asks`, `protected_push_always_asks`: in every mode but
//!   open neither is held, whatever is declared.
//! - `open_holds_all_but_off`: open asks nothing.
//! - `rule_deny_stays`: no standing and no mode changes a rule's deny.
//! - `need_pass_iff`: a call passes exactly when its site passed and every
//!   effect it needs is held.
//! - `project_never_widens`: whatever a project file says, the effective
//!   standing is at least as strict as the operator's, and a project file
//!   cannot declare `held` (`project_cannot_hold`), and `project_word_only_narrows`
//!   says the same when a file may say nothing.
//! - `no_operator_never_asks`: with no operator a question is a deny.
//! - `approval_never_lifts_deny`, `pass_needs_answer`: an answer passes only
//!   an `ask`, and only when it is `once` or `session`.
//! - `compound_never_covered`, `cover_is_prefix`, `cover_same_reach`,
//!   `cover_includes_its_call`, `empty_covers_nothing`: what a session
//!   approval covers.
//! - `folders_cover_subset`, `folders_cover_read_only`,
//!   `secret_never_covered`: what a session approval of folders covers; a
//!   folder lies under another by whole path components, never by letters.
//! - `hosts_cover_subset`: hosts are covered by equality, with no wildcard.
//! - `declared_prefix_plain_only`: a prefix the operator declared passes
//!   one plain argv and nothing else.
//! - `session_clears_no_write_or_outside`, `child_cover_narrows`: the rungs
//!   a session's approvals clear, and what of them a child gets.
//! - `approval_meets_nothing`, `passed_owed_not_settled`: an owed step the
//!   operator allowed once stays owed until its rule passes by itself.
use super::grants::Grants;

mod work;
use super::run::Approved;
use crate::guard::{Decision, combine};
use alloc::vec::Vec;
pub use work::{WorkBy, WorkPlace, covers_work, grants_work, workable};

/// How much the operator is asked, from the most to the least. Which mode
/// a session may be in, and who may switch it, are `native::mode`'s.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mode {
    /// Also ask before a change inside the sandbox, and before a commit.
    Confirm,
    /// The default: ask beyond the work tree, and once before a commit.
    Auto,
    /// Ask only to leave the sandbox: a commit is held too.
    Flow,
    /// No sandbox and no question; only what a file turns off is refused.
    Open,
}

/// What a call's effect touches.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Class {
    /// Reading.
    Observe,
    /// Changing the work tree inside the sandbox.
    Change,
    /// One local commit, made by the host (#852).
    Commit,
    /// Anything further that stays contained, such as the network.
    Reach,
    /// Anything outside the sandbox.
    Outside,
    /// A push to a default or protected branch, or a forced push.
    Guarded,
}

/// An effect's standing: held, to be asked about, or off.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Standing {
    Held,
    Ask,
    Off,
}

/// What the operator said to a question.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Answer {
    /// Allow this call.
    Once,
    /// Allow this call and its kind for the session.
    Session,
    /// Refuse (a dismissal is a refusal).
    Refuse,
}

/// How far a call reaches beyond the sandbox.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Reach {
    Network,
    Outside,
}

/// The effective standing. `declared` is what the operator's or the
/// project's file says, `None` where neither says a word: a mode supplies
/// the word only there, and confirm still asks about a change and a commit.
pub fn standing(mode: Mode, class: Class, declared: Option<Standing>) -> Standing {
    match (mode, declared) {
        (_, Some(Standing::Off)) => Standing::Off,
        (Mode::Open, _) => Standing::Held,
        (_, Some(Standing::Ask)) => Standing::Ask,
        (_, Some(Standing::Held)) => match (class, mode) {
            (Class::Outside | Class::Guarded, _) => Standing::Ask,
            (Class::Change | Class::Commit, Mode::Confirm) => Standing::Ask,
            _ => Standing::Held,
        },
        (_, None) => unsaid(mode, class),
    }
}

/// A sandboxed mode's word where no file says one.
fn unsaid(mode: Mode, class: Class) -> Standing {
    match (class, mode) {
        (Class::Observe, _) => Standing::Held,
        (Class::Change, Mode::Auto | Mode::Flow) => Standing::Held,
        (Class::Commit, Mode::Flow) => Standing::Held,
        _ => Standing::Ask,
    }
}

/// What the files say of an effect, a project's word and the operator's:
/// the stricter where both speak, the one that speaks where only one does.
pub fn worded(project: Option<Standing>, operator: Option<Standing>) -> Option<Standing> {
    match (project, operator) {
        (None, word) => word,
        (Some(word), None) => Some(word),
        (Some(project), Some(operator)) => Some(effective(project, operator)),
    }
}

/// The standing of an effect when a project file and the operator each
/// say one: the stricter of the two, so a repository can only narrow what
/// the operator allows. A project that says nothing counts as `Held`, the
/// loosest, and changes nothing.
pub fn effective(project: Standing, operator: Standing) -> Standing {
    match (project, operator) {
        (Standing::Off, _) => Standing::Off,
        (_, Standing::Off) => Standing::Off,
        (Standing::Ask, _) => Standing::Ask,
        (_, Standing::Ask) => Standing::Ask,
        (Standing::Held, Standing::Held) => Standing::Held,
    }
}

/// Whether a project file may declare this standing: it can set `ask` or
/// `off`, never `held`. A file that says `held` is refused at session
/// start, not ignored.
pub fn project_ok(declared: Standing) -> bool {
    !matches!(declared, Standing::Held)
}

/// What a standing decides.
pub fn decision(s: Standing) -> Decision {
    match s {
        Standing::Held => Decision::Pass,
        Standing::Ask => Decision::Ask,
        Standing::Off => Decision::Deny,
    }
}

/// What a call needs: the site's decision joined with every effect's
/// standing; with no operator present a question is a deny.
pub fn need(site: Decision, stands: &[Standing], present: bool) -> Decision {
    let mut d = site;
    let mut index = 0;
    while index < stands.len() {
        d = combine(d, decision(stands[index]));
        index += 1;
    }
    match d {
        Decision::Ask if !present => Decision::Deny,
        Decision::Pass | Decision::Ask | Decision::Deny => d,
    }
}

/// What an answer does to a decision: only an `ask` is ever passed, and
/// only by `once` or `session`.
pub fn settle(d: Decision, answer: Option<Answer>) -> Decision {
    match d {
        Decision::Deny => Decision::Deny,
        Decision::Pass => Decision::Pass,
        Decision::Ask => match answer {
            Some(Answer::Once | Answer::Session) => Decision::Pass,
            Some(Answer::Refuse) => Decision::Deny,
            None => Decision::Ask,
        },
    }
}

/// Whether `words` are the first words of `argv`, word for word.
fn prefix(words: &[u64], argv: &[u64]) -> bool {
    if words.len() > argv.len() {
        return false;
    }
    let mut same = true;
    let mut index = 0;
    while index < words.len() {
        if words[index] != argv[index] {
            same = false;
        }
        index += 1;
    }
    same
}

/// Whether a session approval (held for the reach `granted` and these `words`)
/// covers a call of reach `call` whose command is `argv`, or is not one
/// plain argv (`None`).
pub fn covers(granted: Reach, words: &[u64], call: Reach, argv: Option<&[u64]>) -> bool {
    let Some(argv) = argv else {
        return false;
    };
    if words.is_empty() {
        return false;
    }
    let same = match (granted, call) {
        (Reach::Network, Reach::Network) | (Reach::Outside, Reach::Outside) => true,
        (Reach::Network, Reach::Outside) | (Reach::Outside, Reach::Network) => false,
    };
    same && prefix(words, argv)
}

/// A folder a call asks to be shown, as the host read it: its path as
/// interned components of the path with every link resolved, whether it is
/// asked for writing, and whether it may hold a sign-in.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Folder {
    pub path: Vec<u64>,
    pub write: bool,
    pub secret: bool,
}

/// Whether a session approval may be given for this folder: only one shown
/// read-only that holds no sign-in.
pub fn grantable(folder: &Folder) -> bool {
    !folder.write && !folder.secret
}

/// Whether `path` is one of the granted folders or lies under one, by
/// whole components. An empty grant holds nothing.
fn within(granted: &[Vec<u64>], path: &[u64]) -> bool {
    let mut found = false;
    let mut index = 0;
    while index < granted.len() {
        let folder: &[u64] = &granted[index];
        let begins = prefix(folder, path);
        if begins && !folder.is_empty() {
            found = true;
        }
        index += 1;
    }
    found
}

/// Whether the approved folders cover this one.
fn covered(granted: &[Vec<u64>], folder: &Folder) -> bool {
    let open = grantable(folder);
    let held = within(granted, &folder.path);
    if open { held } else { false }
}

/// Whether the folders approved for the session cover every folder a call
/// asks for. A call that asks for none is not covered.
pub fn covers_folders(granted: &[Vec<u64>], asked: &[Folder]) -> bool {
    if asked.is_empty() {
        return false;
    }
    let mut all = true;
    let mut index = 0;
    while index < asked.len() {
        if !covered(granted, &asked[index]) {
            all = false;
        }
        index += 1;
    }
    all
}

/// Whether `host` is one of the granted hosts.
fn named(granted: &[u64], host: u64) -> bool {
    let mut found = false;
    let mut index = 0;
    while index < granted.len() {
        if granted[index] == host {
            found = true;
        }
        index += 1;
    }
    found
}

/// Whether the hosts approved for the session cover every host a call
/// asks for, each by equality. A call that asks for none is not covered.
pub fn covers_hosts(granted: &[u64], asked: &[u64]) -> bool {
    if asked.is_empty() {
        return false;
    }
    let mut all = true;
    let mut index = 0;
    while index < asked.len() {
        if !named(granted, asked[index]) {
            all = false;
        }
        index += 1;
    }
    all
}

/// Whether a prefix the operator declared passes this command without a
/// question: only one plain argv that begins with its words.
pub fn declared(words: &[u64], argv: Option<&[u64]>) -> bool {
    let Some(argv) = argv else {
        return false;
    };
    !words.is_empty() && prefix(words, argv)
}

/// The rungs the session's approvals of folders and hosts clear for a call:
/// never a write and never `outside`.
pub fn session_rungs(folders: bool, hosts: bool) -> Approved {
    Approved {
        write: false,
        network: hosts,
        folders,
        outside: false,
    }
}

/// What of its parent's cleared rungs a child gets: only what its own
/// grants allow.
pub fn child_rungs(child: Grants, parent: Approved) -> Approved {
    Approved {
        write: parent.write && child.write,
        network: parent.network && child.network,
        folders: parent.folders && child.read,
        outside: false,
    }
}

/// Whether an answer leaves the rule's requirement met. It never does: an
/// answer records no witness.
pub fn met_after(met: bool, answer: Option<Answer>) -> bool {
    match answer {
        None | Some(Answer::Once | Answer::Session | Answer::Refuse) => met,
    }
}

/// An owed step of a turn: what a rule still requires before the turn may
/// settle (the stop site's bound applies as before).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Owed {
    /// Nothing is owed.
    Clear,
    /// The rule refused and its requirement is not met.
    Owing,
    /// The operator allowed the call once, and the requirement is still not met.
    Passed,
}

/// What an answer does to an owed step: an approval turns `Owing` into
/// `Passed` and never into `Clear`.
pub fn approve(step: Owed, answer: Option<Answer>) -> Owed {
    match (step, answer) {
        (Owed::Owing, Some(Answer::Once | Answer::Session)) => Owed::Passed,
        _ => step,
    }
}

/// The step after its rule is judged again with no approval: only being met
/// clears it.
pub fn renew(step: Owed, met: bool) -> Owed {
    match step {
        Owed::Clear => Owed::Clear,
        Owed::Owing | Owed::Passed => {
            if met {
                Owed::Clear
            } else {
                step
            }
        }
    }
}

/// Whether an owed step lets the turn settle: only a cleared one.
pub fn settled(step: Owed) -> bool {
    match step {
        Owed::Clear => true,
        Owed::Owing | Owed::Passed => false,
    }
}

#[cfg(test)]
mod tests;
