//! What a call needs of the operator (#550): the standing of each effect,
//! as the host built it from the defaults and the harness files, and the
//! reading of a call into what it reaches for.
//!
//! The kernels are Core's, proved: `approval::standing` (a mode can only
//! add a question; `outside` is never held), `approval::need` (a call
//! passes only when its site passed and every effect it needs is held, and
//! with no operator a question is a deny) and `approval::effective` (the
//! stricter of the project file's standing and the operator's).
use crate::tool::{Call, Kind};
use writfold_core::native::approval::{Class, Mode, Standing, standing};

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

/// The reading of a `run` call's flags, as the provider's decoder writes
/// them (`serde_json` compact: `"network":true`, `"read":["~/x"]`).
fn flag(args: &str, key: &str) -> bool {
    args.contains(&format!("\"{key}\":true"))
}

fn listed(args: &str, key: &str) -> bool {
    let open = format!("\"{key}\":[");
    args.find(&open).is_some_and(|at| {
        let from = at.saturating_add(open.len());
        !args.get(from..).unwrap_or_default().starts_with(']')
    })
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

/// Whether a command may write in the work tree. Arguments that name
/// `write` and do not say `false` count as asking to.
fn writes(args: &str) -> bool {
    args.contains("\"write\"") && !args.contains("\"write\":false")
}

/// Everything a call reaches for, never empty. A call may need several
/// rungs at once; the operator is asked about all of them in one box, and
/// one answer covers exactly those (#969).
pub fn reaches(call: &Call) -> Vec<Reach> {
    match call.kind {
        Kind::Shell => shell(call),
        Kind::Write | Kind::Worktree => vec![Reach::Change],
        Kind::Kb if call.net => vec![Reach::Network],
        Kind::Deliver => vec![Reach::Deliver],
        Kind::Publish => vec![Reach::Publish],
        Kind::Commit => vec![Reach::Commit],
        Kind::Web => vec![Reach::Web],
        Kind::Read
        | Kind::Kb
        | Kind::Skill
        | Kind::Spawn
        | Kind::Mail
        | Kind::Ask
        | Kind::Report => {
            vec![Reach::Observe]
        }
    }
}

fn shell(call: &Call) -> Vec<Reach> {
    let mut all = Vec::new();
    // A commit or a push typed into `run` is a publish, asked about as one,
    // whatever sandbox rung it also asks for.
    if posts(&call.subject) {
        all.push(Reach::Publish);
    }
    if flag(&call.args, "outside") {
        // No sandbox is every other rung at once.
        all.push(Reach::Outside);
        return all;
    }
    if flag(&call.args, "network") {
        all.push(Reach::Network);
    }
    if listed(&call.args, "read") || listed(&call.args, "write") {
        all.push(Reach::Folders);
    }
    if writes(&call.args) {
        all.push(Reach::Change);
    }
    // The work tree is read-only for a command that did not ask to write.
    if all.is_empty() {
        all.push(Reach::Observe);
    }
    all
}

/// Whether a call asks for a rung above what a contained command has: the
/// network, folders beyond the tree, or no sandbox at all.
pub fn above_standing(call: &Call) -> bool {
    reaches(call).iter().any(|reach| {
        matches!(
            reach,
            Reach::Network | Reach::Folders | Reach::Outside | Reach::Web
        )
    })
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

/// The standing of each effect for a session.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Standings {
    pub change: Standing,
    pub network: Standing,
    pub folders: Standing,
    pub deliver: Standing,
    pub publish: Standing,
    /// The `commit` tool (#853).
    pub commit: Standing,
    pub web: Standing,
    /// Posting a report about Writfold itself (#892). No call reaches for
    /// it: the host posts, so it is not a [`Reach`].
    pub report: Standing,
    pub outside: Standing,
    /// The origins the operator's own file lets `web` reach (`[web] allow`).
    /// Empty: no web at all (#677).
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
        let declared = match reach {
            Reach::Observe => Standing::Held,
            Reach::Change => self.change,
            Reach::Network => self.network,
            Reach::Folders => self.folders,
            Reach::Outside => self.outside,
            Reach::Deliver => self.deliver,
            Reach::Publish => self.publish,
            Reach::Commit => self.commit,
            // No origin until the operator's own file names one.
            Reach::Web if self.web_operator.is_empty() => Standing::Off,
            Reach::Web => self.web,
        };
        match standing(mode, reach.class(), Some(declared)) {
            Standing::Held => "held",
            Standing::Ask => "asks",
            Standing::Off => "off",
        }
    }
}

impl Default for Standings {
    /// Everything inside a session's own authority is held; only `outside`
    /// asks, as the kernel makes it. The host sets the rest.
    fn default() -> Self {
        Standings {
            change: Standing::Held,
            network: Standing::Held,
            folders: Standing::Held,
            deliver: Standing::Held,
            publish: Standing::Held,
            commit: Standing::Held,
            web: Standing::Held,
            // Held would post without a reader; only the operator says so.
            report: Standing::Ask,
            web_operator: Vec::new(),
            web_project: None,
            servers: Vec::new(),
            outside: Standing::Ask,
            never_outside: Vec::new(),
            modes: ModeSet::default(),
            ask_wait_s: None,
        }
    }
}

impl Standings {
    /// The declared standing of a reach.
    pub fn declared(&self, reach: Reach) -> Standing {
        match reach {
            Reach::Observe => Standing::Held,
            Reach::Change => self.change,
            Reach::Network => self.network,
            Reach::Folders => self.folders,
            Reach::Deliver => self.deliver,
            Reach::Publish => self.publish,
            Reach::Commit => self.commit,
            Reach::Web => self.web,
            Reach::Outside => self.outside,
        }
    }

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
        let words: Vec<&str> = command.split_whitespace().collect();
        self.never_outside
            .iter()
            .find(|prefix| {
                prefix.len() <= words.len() && prefix.iter().zip(&words).all(|(a, b)| a == b)
            })
            .map(|prefix| prefix.join(" "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::id::{AgentId, CallId};

    fn call(kind: Kind, subject: &str, args: &str) -> Call {
        Call {
            net: false,
            shows: Vec::new(),
            commit: None,
            id: CallId(1),
            agent: AgentId::MAIN,
            tool: "run".into(),
            kind,
            subject: subject.into(),
            args: args.into(),
        }
    }

    #[test]
    fn a_call_is_read_as_everything_it_reaches_for() {
        let run = |args: &str| reaches(&call(Kind::Shell, "cargo test", args));
        assert_eq!(run(""), [Reach::Observe]);
        assert_eq!(run(r#"{"write":false}"#), [Reach::Observe]);
        assert_eq!(run(r#"{"why":"to \"write\" it"}"#), [Reach::Observe]);
        assert_eq!(run(r#"{"write":true}"#), [Reach::Change]);
        assert_eq!(run(r#"{"write": true}"#), [Reach::Change], "not compact");
        assert_eq!(run(r#"{"network":true,"why":"x"}"#), [Reach::Network]);
        assert_eq!(run(r#"{"read":["~/.config/gh"]}"#), [Reach::Folders]);
        assert_eq!(run(r#"{"read":[]}"#), [Reach::Observe]);
        assert_eq!(
            run(r#"{"network":true,"read":["/x"],"write":true}"#),
            [Reach::Network, Reach::Folders, Reach::Change]
        );
        assert_eq!(run(r#"{"network":true,"outside":true}"#), [Reach::Outside]);
        let push = |args: &str| reaches(&call(Kind::Shell, "git push", args));
        assert_eq!(
            push(r#"{"outside":true}"#),
            [Reach::Publish, Reach::Outside]
        );
        assert_eq!(
            push(r#"{"network":true,"write":["/x/.git"]}"#),
            [
                Reach::Publish,
                Reach::Network,
                Reach::Folders,
                Reach::Change
            ]
        );
        for (kind, reach) in [
            (Kind::Read, Reach::Observe),
            (Kind::Write, Reach::Change),
            (Kind::Publish, Reach::Publish),
            (Kind::Ask, Reach::Observe),
        ] {
            assert_eq!(reaches(&call(kind, "a", "")), [reach]);
        }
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
