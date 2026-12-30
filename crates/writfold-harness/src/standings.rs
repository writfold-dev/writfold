//! What a call needs of the operator (#550): the standing of each effect,
//! as the host built it from the defaults and the harness files, and the
//! reading of a call into what it reaches for.
//!
//! The kernels are Core's, proved: `approval::standing` (a mode can only
//! add a question; `outside` is never held), `authority::decide` and
//! `authority::permit` (a call passes only when its site passed and every
//! effect it needs is held, and with no operator a question is a deny) and
//! `approval::effective` (the stricter of the project file's standing and
//! the operator's).
use writfold_core::guard::Decision;
pub use writfold_core::native::approval::Standing;
use writfold_core::native::approval::{Class, Mode};
use writfold_core::native::authority::{self, By, Effect, Word};

mod statement;
mod words;
use crate::wants::{Act, At, Want};
pub use statement::{FileStatement, KeptEntry, Rules, ScopeKind, StatementSource, StatementTable};
pub(crate) use words::done;
pub use words::{DECLARED, OWN_FILE, PROJECT_FILE, Words};

/// One thing a call reaches for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Reach {
    /// Reads, and anything that asks for nothing.
    Observe,
    /// A change inside the sandbox.
    Change,
    /// `"network": true`.
    Network,
    /// A folder beyond the work tree (`"read"` or `"write"` lists).
    Folders,
    /// `"outside": true`: no sandbox at all.
    Outside,
    /// Checking a delivery candidate.
    Deliver,
    /// Posting a delivery candidate.
    Publish,
    /// One local commit made by the host (#853). Never a publish: nothing
    /// leaves the machine.
    Commit,
    /// Fetching a web page through the crawler's fetch path (#677).
    Web,
}

impl Reach {
    /// What a person reads in a refusal.
    pub fn words(self) -> &'static str {
        match self {
            Reach::Observe => "reading",
            Reach::Change => "changing the work tree",
            Reach::Network => "the network",
            Reach::Folders => "a folder outside the work tree",
            Reach::Outside => "running outside the sandbox",
            Reach::Deliver => "delivery",
            Reach::Publish => "publishing",
            Reach::Commit => "committing",
            Reach::Web => "fetching a web page",
        }
    }

    /// The name a harness file gives it.
    pub fn name(self) -> &'static str {
        match self {
            Reach::Observe => "read",
            Reach::Change => "change",
            Reach::Network => "network",
            Reach::Folders => "folders",
            Reach::Outside => "outside",
            Reach::Deliver => "deliver",
            Reach::Publish => "publish",
            Reach::Commit => "commit",
            Reach::Web => "web",
        }
    }

    /// The kernel's class of it.
    pub fn class(self) -> Class {
        match self {
            Reach::Observe => Class::Observe,
            Reach::Change => Class::Change,
            Reach::Commit => Class::Commit,
            Reach::Outside => Class::Outside,
            Reach::Network | Reach::Folders | Reach::Deliver | Reach::Publish | Reach::Web => {
                Class::Reach
            }
        }
    }
}

/// Whether a command line holds a commit or a push, as Core's reader sees
/// it (#469): `git commit` and `git push` with git's own options set
/// aside, and any `git` whose subcommand is not plain text, which cannot be
/// told from one. A command the reader cannot follow is a miss for the
/// guard, so it is the delivery guard at the publish site that refuses it.
pub fn posts(command: &str) -> bool {
    let (commit, push) = posted(command);
    commit || push
}

/// Whether one command of a line may be what `prefix` names (#1355): a word
/// that expands, or one the reader did not follow, may be any word, so a
/// command that cannot be read is covered by every prefix.
fn may_be(prefix: &[String], inv: &writfold_core::command::Invocation, expands: &[bool]) -> bool {
    let runs_text = (inv.words.first()).is_some_and(|name| SHELLS.contains(&name.as_str()));
    if inv.unread || (runs_text && expands.iter().skip(1).any(|one| *one)) {
        return true;
    }
    let mut words = inv.words.clone();
    for (at, word) in words.iter_mut().enumerate().take(prefix.len()) {
        if expands.get(at).copied().unwrap_or(false) {
            // It may be this word of the prefix, and every one after it.
            let same = |(at, (a, b)): (usize, (&String, &String))| {
                a == b || (at == 0 && a.rsplit('/').next() == b.rsplit('/').next())
            };
            return prefix.iter().zip(&inv.words).take(at).enumerate().all(same);
        }
        if at == 0 {
            // A command is known by its name, however its path was written.
            let first = prefix.first();
            if let Some(first) = first.filter(|first| first.rsplit('/').next() == Some(word)) {
                word.clone_from(first);
            }
        }
    }
    writfold_core::command::matches(prefix, &words)
}

/// The commands that run the words they are given.
const SHELLS: [&str; 6] = ["sh", "bash", "zsh", "dash", "ksh", "eval"];

/// The two apart, as (commit, push). A `git` whose subcommand is not plain
/// text counts as a push, the farther of them.
pub fn posted(command: &str) -> (bool, bool) {
    let words = |text: &[&str]| -> Vec<String> { text.iter().map(|w| (*w).to_owned()).collect() };
    let (commit, push) = (words(&["git", "commit"]), words(&["git", "push"]));
    let read = writfold_core::command::read_invocations(command, "/", None);
    let commits =
        (read.iter()).any(|(inv, _)| writfold_core::command::matches(&commit, &inv.words));
    let pushes = read.iter().any(|(inv, expands)| {
        writfold_core::command::matches(&push, &inv.words)
            || (inv.words.first().is_some_and(|name| name == "git")
                && expands.get(1).copied().unwrap_or(false))
    });
    (commits, pushes)
}

/// Whether a command line stages or commits by hand. A contained command
/// cannot write `.git`, and the `commit` tool is how a session commits, so
/// such a call is refused before anyone is asked (#853).
pub fn commits_by_hand(command: &str) -> bool {
    let words = |text: &[&str]| -> Vec<String> { text.iter().map(|w| (*w).to_owned()).collect() };
    let (add, commit) = (words(&["git", "add"]), words(&["git", "commit"]));
    writfold_core::command::read_invocations(command, "/", None)
        .iter()
        .any(|(inv, _)| {
            writfold_core::command::matches(&add, &inv.words)
                || writfold_core::command::matches(&commit, &inv.words)
        })
}

/// Whether a command line adds a worktree by hand: a contained command
/// cannot write `.git`, and the `worktree` tool is how a session does it.
pub fn adds_a_worktree(command: &str) -> bool {
    let add: Vec<String> = ["git", "worktree", "add"].map(str::to_owned).to_vec();
    writfold_core::command::read_invocations(command, "/", None)
        .iter()
        .any(|(inv, _)| writfold_core::command::matches(&add, &inv.words))
}

/// The reach the operator's words name an effect by; `None` for what needs
/// no name of its own, as a read of the tree.
pub(crate) fn reach_of(want: &Want) -> Option<Reach> {
    let beyond = matches!(want.at, At::Beyond | At::Guarded);
    Some(match want.act {
        Act::Write if beyond => Reach::Folders,
        Act::Read if beyond => Reach::Folders,
        Act::Write => Reach::Change,
        Act::Run if want.at == At::Guarded => Reach::Outside,
        Act::Reach => Reach::Network,
        Act::Fetch => Reach::Web,
        Act::Push | Act::Publish => Reach::Publish,
        Act::Commit => Reach::Commit,
        Act::Deliver => Reach::Deliver,
        Act::Read
        | Act::Run
        | Act::Send
        | Act::Report
        | Act::Kb
        | Act::Gate
        | Act::Plan
        | Act::Skill
        | Act::Spawn
        | Act::Mail
        | Act::Ask => return None,
    })
}

/// The reaches of what a call does, never empty, in the order a box names
/// them. With no sandbox, its network, folders and changes are that.
pub(crate) fn reaches_in(musts: &[Want]) -> Vec<Reach> {
    let found: Vec<Reach> = musts.iter().filter_map(reach_of).collect();
    let outside = found.contains(&Reach::Outside);
    let order = [
        Reach::Publish,
        Reach::Outside,
        Reach::Network,
        Reach::Folders,
        Reach::Change,
        Reach::Deliver,
        Reach::Commit,
        Reach::Web,
    ];
    let within = |reach| matches!(reach, Reach::Network | Reach::Folders | Reach::Change);
    let mut all: Vec<Reach> = (order.into_iter())
        .filter(|reach| found.contains(reach) && !(outside && within(*reach)))
        // What a publish asks about covers the commit typed with it.
        .filter(|reach| *reach != Reach::Commit || !found.contains(&Reach::Publish))
        .collect();
    if all.is_empty() {
        all.push(Reach::Observe);
    }
    all
}

/// An MCP server the operator's file names.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Server {
    pub name: String,
    pub command: Vec<String>,
}

/// What one sitting says of the mode (#1297): the command line's word, the
/// operator's file's, the ceiling and whether the session goes on from an
/// earlier sitting. It is journaled with the rest of the configuration, so
/// a replay reaches the same mode.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ModeSet {
    /// `--mode NAME` or `--open`.
    pub flag: Option<Mode>,
    /// `[mode] start` of the operator's own file.
    pub file: Option<Mode>,
    /// The loosest mode this sitting may be in.
    pub ceiling: Mode,
    /// The operator's own file keeps open in Shift+Tab.
    pub kept: bool,
    /// The session goes on from an earlier sitting.
    pub resumed: bool,
}

impl Default for ModeSet {
    fn default() -> Self {
        ModeSet {
            flag: None,
            file: None,
            ceiling: Mode::Open,
            kept: false,
            resumed: false,
        }
    }
}

/// What the files say of each effect for a session.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Standings {
    /// The operator's own file.
    pub operator: Words,
    /// The projects' files: each can only narrow.
    pub project: Words,
    /// Posting a report about Writfold itself (#892). No call reaches for
    /// it: the host posts, so it is not a [`Reach`].
    pub report: Standing,
    /// The origins the operator's own file lets `web` reach (`[web] allow`).
    /// A listed origin is fetched without a question; any other is asked
    /// about (#677, #1339).
    pub web_operator: Vec<String>,
    /// The origins a project's files list, met together; `None` when no
    /// project file names a list. A project can only remove an origin.
    pub web_project: Option<Vec<String>>,
    /// The MCP servers the operator's own file names (#469): a server's
    /// name and its command, so the box can say what a publish starts.
    /// Never the environment it is given.
    pub servers: Vec<Server>,
    /// Commands (as leading words) a project says never run outside.
    pub never_outside: Vec<Vec<String>>,
    /// What this sitting says of the session's mode.
    pub modes: ModeSet,
    /// How long a request waits for the operator, in seconds (`[ask]
    /// wait_s`); none waits for ever.
    pub ask_wait_s: Option<u64>,
    /// Statement-grammar rules with file/line provenance (#1354, #1314).
    pub rules: Rules,
}

impl Standings {
    /// How `report` stands, in a word: no mode moves it.
    pub fn report_word(&self) -> &'static str {
        match self.report {
            Standing::Held => "held",
            Standing::Ask => "asks",
            Standing::Off => "off",
        }
    }

    /// How an effect stands in a mode, as the kernel gives it, in a word.
    pub fn word(&self, reach: Reach, mode: Mode) -> &'static str {
        let mut said = self.statements();
        // The word is about an origin on no list, which `web = "held"` does
        // not hold.
        if reach == Reach::Web {
            said.retain(|one| (one.word(), one.by()) != (Word::Hold, By::OwnFile));
        }
        said.extend(authority::mode(mode));
        let (act, at) = words::done(reach);
        let effect = Effect {
            act,
            at,
            name: Vec::new(),
            call: 0,
        };
        match authority::decide(&said, &effect, true, true).word {
            Decision::Pass => "held",
            Decision::Ask => "asks",
            Decision::Deny => "off",
        }
    }
}

impl Default for Standings {
    /// Everything inside a session's own authority is held by the
    /// operator's word; only `outside` asks. The host reads the files.
    fn default() -> Self {
        let held = Some(Standing::Held);
        Standings {
            operator: Words {
                change: held,
                network: held,
                folders: held,
                deliver: held,
                publish: held,
                commit: held,
                web: held,
                outside: Some(Standing::Ask),
            },
            project: Words::default(),
            // Held would post without a reader; only the operator says so.
            report: Standing::Ask,
            web_operator: Vec::new(),
            web_project: None,
            servers: Vec::new(),
            never_outside: Vec::new(),
            modes: ModeSet::default(),
            ask_wait_s: None,
            rules: Rules::default(),
        }
    }
}

impl Standings {
    /// Whether `origin` may be fetched (#677): the operator lists it and the
    /// project, if it lists any, lists it too (Core's `native::web::allowed`,
    /// proved). With no operator list there is no web.
    pub fn web_allowed(&self, origin: &str) -> bool {
        let held = |list: &[String]| list.iter().any(|entry| entry == origin);
        writfold_core::native::web::allowed(
            held(&self.web_operator),
            self.web_project.as_deref().map(held),
        )
    }

    /// Whether a project says this command never runs outside the sandbox.
    pub fn forbidden_outside(&self, command: &str) -> Option<String> {
        let read = writfold_core::command::read_invocations(command, "/", None);
        let words: Vec<String> = command.split_whitespace().map(str::to_owned).collect();
        (self.never_outside.iter())
            .find(|prefix| {
                words.starts_with(prefix)
                    || (read.iter()).any(|(inv, expands)| may_be(prefix, inv, expands))
            })
            .map(|prefix| prefix.join(" "))
    }

    /// Whether `outside:<cmd>` in `[ask]` covers this command: unreadable
    /// commands count as covered (#1354).
    pub fn asked_outside(&self, command: &str) -> Option<(String, bool)> {
        let read = writfold_core::command::read_invocations(command, "/", None);
        let words: Vec<String> = command.split_whitespace().map(str::to_owned).collect();
        (self.rules.ask_outside_cmds.iter())
            .find(|(prefix, _)| {
                words.starts_with(prefix)
                    || (read.iter()).any(|(inv, expands)| may_be(prefix, inv, expands))
            })
            .map(|(prefix, own)| (prefix.join(" "), *own))
    }

    /// Whether `network:<cmd>` in `[never]` covers this command: unreadable
    /// commands count as covered (#1354).
    pub fn forbidden_network(&self, command: &str) -> Option<(String, bool)> {
        let read = writfold_core::command::read_invocations(command, "/", None);
        let words: Vec<String> = command.split_whitespace().map(str::to_owned).collect();
        (self.rules.never_network_cmds.iter())
            .find(|(prefix, _)| {
                words.starts_with(prefix)
                    || (read.iter()).any(|(inv, expands)| may_be(prefix, inv, expands))
            })
            .map(|(prefix, own)| (prefix.join(" "), *own))
    }

    /// Whether `network:<cmd>` in `[hold]` covers this command: only a single
    /// plain invocation read cleanly without unreadable shell constructs or
    /// expanding prefix words counts (#1354, #983).
    pub fn held_network_command(&self, command: &str) -> bool {
        if self.rules.held_network_cmds.is_empty() {
            return false;
        }
        let read = writfold_core::command::read_invocations(command, "/", None);
        if read.len() != 1 {
            return false;
        }
        let Some((inv, expands)) = read.first() else {
            return false;
        };
        if inv.unread {
            return false;
        }
        self.rules.held_network_cmds.iter().any(|prefix| {
            !prefix.is_empty()
                && !expands.iter().take(prefix.len()).any(|e| *e)
                && writfold_core::command::matches(prefix, &inv.words)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_named_command_is_read_however_the_line_runs_it() {
        let standings = Standings {
            never_outside: vec![vec!["git".into(), "push".into()]],
            ..Standings::default()
        };
        for line in [
            "sh -c 'git push'",
            "bash -c \"cd x && git push origin\"",
            "env X=1 git push",
            "X=1 /usr/bin/git -C y push",
            "true; git push",
            "echo $(git push)",
            "$tool push",
            "git $verb",
            "sh -c \"$script\"",
            "eval $line",
        ] {
            assert!(standings.forbidden_outside(line).is_some(), "{line}");
        }
        for line in ["git status", "echo git push", "echo $x"] {
            assert!(standings.forbidden_outside(line).is_none(), "{line}");
        }
    }

    #[test]
    fn a_command_named_by_its_path_is_covered_when_a_later_word_expands() {
        let standings = Standings {
            never_outside: vec![vec!["/usr/bin/git".into(), "push".into()]],
            ..Standings::default()
        };
        for line in ["git $verb", "/opt/bin/git $verb", "/usr/bin/git push"] {
            assert!(standings.forbidden_outside(line).is_some(), "{line}");
        }
        assert!(standings.forbidden_outside("hg $verb").is_none());
    }

    #[test]
    fn a_project_names_commands_that_never_run_outside() {
        let standings = Standings {
            never_outside: vec![vec!["git".into(), "push".into()], vec!["rm".into()]],
            ..Standings::default()
        };
        assert_eq!(
            standings
                .forbidden_outside("git push origin main")
                .as_deref(),
            Some("git push")
        );
        assert_eq!(
            standings.forbidden_outside("rm -rf x").as_deref(),
            Some("rm")
        );
        assert_eq!(standings.forbidden_outside("git status"), None);
        assert_eq!(
            standings.forbidden_outside("rmdir x"),
            None,
            "whole words only"
        );
    }
}
