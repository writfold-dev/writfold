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

/// What a call reaches for, the least rung of the ladder that would work.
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
            Reach::Web => "web",
        }
    }

    /// The kernel's class of it.
    pub fn class(self) -> Class {
        match self {
            Reach::Observe => Class::Observe,
            Reach::Change => Class::Change,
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
    let words = |text: &[&str]| -> Vec<String> { text.iter().map(|w| (*w).to_owned()).collect() };
    let (commit, push) = (words(&["git", "commit"]), words(&["git", "push"]));
    writfold_core::command::read_invocations(command, "/", None)
        .iter()
        .any(|(inv, expands)| {
            writfold_core::command::matches(&commit, &inv.words)
                || writfold_core::command::matches(&push, &inv.words)
                || (inv.words.first().is_some_and(|name| name == "git")
                    && expands.get(1).copied().unwrap_or(false))
        })
}

/// What a call reaches for.
pub fn reach_of(call: &Call) -> Reach {
    match call.kind {
        Kind::Write => Reach::Change,
        Kind::Kb if call.net => Reach::Network,
        Kind::Shell if flag(&call.args, "outside") => Reach::Outside,
        // A commit or a push typed into `run` is a publish, asked about as
        // one, whatever sandbox rung it also asks for.
        Kind::Shell if posts(&call.subject) => Reach::Publish,
        Kind::Shell if flag(&call.args, "network") => Reach::Network,
        Kind::Shell if listed(&call.args, "read") || listed(&call.args, "write") => Reach::Folders,
        // A contained command may change the work tree.
        Kind::Shell => Reach::Change,
        Kind::Deliver => Reach::Deliver,
        Kind::Publish => Reach::Publish,
        Kind::Web => Reach::Web,
        Kind::Read | Kind::Kb | Kind::Skill | Kind::Spawn | Kind::Mail | Kind::Ask => {
            Reach::Observe
        }
    }
}

/// Whether a call asks for a rung above what a contained command has: the
/// network, folders beyond the tree, or no sandbox at all.
pub fn above_standing(call: &Call) -> bool {
    matches!(
        reach_of(call),
        Reach::Network | Reach::Folders | Reach::Outside | Reach::Web
    )
}

/// An MCP server the operator's file names.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Server {
    pub name: String,
    pub command: Vec<String>,
}

/// The standing of each effect for a session.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Standings {
    pub change: Standing,
    pub network: Standing,
    pub folders: Standing,
    pub deliver: Standing,
    pub publish: Standing,
    pub web: Standing,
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
    /// Confirm mode is on: the operator switched it, and it is journaled.
    pub confirm: bool,
    /// How long a request waits for the operator, in seconds (`[ask]
    /// wait_s`); none waits for ever.
    pub ask_wait_s: Option<u64>,
}

impl Standings {
    /// How an effect stands in a mode, as the kernel gives it, in a word.
    pub fn word(&self, reach: Reach, confirm: bool) -> &'static str {
        let mode = if confirm { Mode::Confirm } else { Mode::Auto };
        let declared = match reach {
            Reach::Observe => Standing::Held,
            Reach::Change => self.change,
            Reach::Network => self.network,
            Reach::Folders => self.folders,
            Reach::Outside => self.outside,
            Reach::Deliver => self.deliver,
            Reach::Publish => self.publish,
            // No origin until the operator's own file names one.
            Reach::Web if self.web_operator.is_empty() => Standing::Off,
            Reach::Web => self.web,
        };
        match standing(mode, reach.class(), declared) {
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
            web: Standing::Held,
            web_operator: Vec::new(),
            web_project: None,
            servers: Vec::new(),
            outside: Standing::Ask,
            never_outside: Vec::new(),
            confirm: false,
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
            id: CallId(1),
            agent: AgentId::MAIN,
            tool: "run".into(),
            kind,
            subject: subject.into(),
            args: args.into(),
        }
    }

    #[test]
    fn a_calls_reach_is_the_least_rung_it_asks_for() {
        let run = |args: &str| reach_of(&call(Kind::Shell, "cargo test", args));
        assert_eq!(run(""), Reach::Change);
        assert_eq!(run(r#"{"network":true,"why":"x"}"#), Reach::Network);
        assert_eq!(run(r#"{"read":["~/.config/gh"]}"#), Reach::Folders);
        assert_eq!(run(r#"{"read":[]}"#), Reach::Change);
        assert_eq!(run(r#"{"network":true,"outside":true}"#), Reach::Outside);
        assert_eq!(reach_of(&call(Kind::Read, "a.rs", "")), Reach::Observe);
        assert_eq!(reach_of(&call(Kind::Write, "a.rs", "")), Reach::Change);
        assert_eq!(reach_of(&call(Kind::Publish, "c", "r")), Reach::Publish);
        assert_eq!(reach_of(&call(Kind::Ask, "q", "")), Reach::Observe);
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
