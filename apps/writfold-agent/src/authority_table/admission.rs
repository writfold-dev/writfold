//! The files the cells are read from, and each tool's own admission.
use super::Said;
use super::rows::Row;
use crate::seen::Seen;
use crate::tools::effects::{self, Paths};
use crate::tools::run::args;
use std::path::PathBuf;
use writfold_core::guard::Fact;
use writfold_core::native::mode;
use writfold_core::native::run::{Door, Plan, gate_plan};
use writfold_harness::engine::Permit;
use writfold_harness::event::Shown;
use writfold_harness::id::AgentId;
use writfold_harness::standings::Standings;
use writfold_harness::tool::{Status, Tool};
use writfold_harness::wants::{Act, Want, Wants};
use writfold_runtime::testdir::Dir;

/// What the tool decides after the engine.
#[derive(Clone, Copy)]
pub(super) enum Then {
    Nothing,
    Run,
    Gate {
        declared: bool,
        network: bool,
    },
    Edit,
    Read,
    Search,
    /// A read of a file in a work folder beyond the tree.
    Shown,
}

fn off(effect: &str) -> String {
    format!("[effects]\n{effect} = \"off\"\n")
}

/// `must Act Place name, ... | would ...`, on one line.
fn written(wants: &Wants) -> String {
    let one = |want: &Want| {
        let name = match want.name.is_empty() {
            true => String::new(),
            false if matches!(want.act, Act::Read | Act::Write) => {
                format!(" /{}", want.name.join("/"))
            }
            false => format!(" {}", want.name.join(" ")),
        };
        format!("{:?} {:?}{name}", want.act, want.at)
    };
    let list = |all: &[Want]| all.iter().map(one).collect::<Vec<_>>().join(", ");
    match wants.would.is_empty() {
        true => list(&wants.must),
        false => format!("{} | would {}", list(&wants.must), list(&wants.would)),
    }
}

pub(super) struct Place {
    _guard: Dir,
    root: PathBuf,
    pub tree: PathBuf,
    pub beyond: PathBuf,
    pub home: PathBuf,
}

const EFFECTS: [&str; 8] = [
    "change", "network", "folders", "deliver", "publish", "commit", "web", "report",
];

fn words(word: &str) -> String {
    let lines: String = (EFFECTS.iter())
        .map(|effect| format!("{effect} = \"{word}\"\n"))
        .collect();
    format!(
        "[effects]\n{lines}outside = \"{}\"\n",
        if word == "held" { "ask" } else { word }
    )
}

impl Place {
    pub(super) fn new() -> Result<Place, String> {
        let said = |why: std::io::Error| why.to_string();
        let guard = Dir::new("authority-table").map_err(said)?;
        let root = std::fs::canonicalize(&guard).map_err(said)?;
        let (tree, beyond, home) = (root.join("tree"), root.join("beyond"), root.join("home"));
        for folder in [tree.join(".git"), beyond.clone(), home.join(".ssh")] {
            std::fs::create_dir_all(folder).map_err(said)?;
        }
        for file in [
            tree.join("a.txt"),
            tree.join(".git/config"),
            beyond.join("there"),
            home.join(".ssh/key"),
        ] {
            std::fs::write(file, "one\n").map_err(said)?;
        }
        Ok(Place {
            _guard: guard,
            root,
            tree,
            beyond,
            home,
        })
    }

    /// A cell without the folders of this run.
    pub(super) fn plain(&self, cell: &str) -> String {
        let named = [
            (&self.tree, "$T"),
            (&self.beyond, "$B"),
            (&self.home, "$H"),
            (&self.root, "$R"),
        ];
        named.iter().fold(cell.to_owned(), |text, (path, name)| {
            text.replace(&path.display().to_string(), name)
        })
    }

    pub(super) fn shows(&self, args: &str) -> Vec<Shown> {
        let roots = crate::roots::Roots::default();
        let session = crate::work::Session {
            tree: &self.tree,
            kb: &self.tree,
            home: Some(&self.home),
            roots: &roots,
        };
        crate::tools::run::folders::shown(args, session)
    }

    /// The standings the real loader makes of the two files.
    pub(super) fn standings(&self, said: Said, never: bool) -> Result<Standings, String> {
        let operator = match said {
            Said::Held => words("held"),
            Said::Ask => words("ask"),
            Said::Off => words("off"),
            Said::NetworkOff => off("network"),
            Said::ChangeOff => off("change"),
            Said::FoldersOff => off("folders"),
            Said::PublishOff => off("publish"),
            Said::OutsideOff => off("outside"),
            _ => String::new(),
        };
        let web = "[web]\nallow = [\"https://listed.example\", \"https://left.example\"]\n";
        let mut project = match said {
            Said::ProjectNo => words("off"),
            _ => String::new(),
        };
        if said == Said::ProjectNo {
            project.push_str("[web]\nallow = [\"https://listed.example\"]\n");
        }
        if never {
            project.push_str("[outside]\nnever = [\"cargo publish\"]\n");
        }
        let mine = self.home.join(".config/writfold/harness.toml");
        let theirs = self.tree.join(".writfold/harness.toml");
        for (file, text) in [(&mine, operator + web), (&theirs, project)] {
            let parent = file.parent().ok_or("no folder")?;
            std::fs::create_dir_all(parent).map_err(|why| why.to_string())?;
            let text = format!("schema = \"writfold-harness/1\"\n{text}");
            std::fs::write(file, text).map_err(|why| why.to_string())?;
        }
        let mut standings = crate::standings::for_session(&[theirs], Some(&self.home))?;
        // As the host has it: with nobody at the terminal flow and open are
        // above the ceiling.
        let present = said != Said::NoOperator;
        standings.modes.ceiling = mode::ceiling(None, None, present);
        Ok(standings)
    }

    /// What the row's tool says the call does, as the table writes it;
    /// `None` for a call the engine runs itself.
    pub(super) fn effects(&self, row: &Row) -> Option<String> {
        let work = crate::work::Folders::default();
        if matches!(row.then, Then::Shown) {
            work.set(&[self.beyond.display().to_string()]);
        }
        let (trees, roots) = (Default::default(), Default::default());
        let paths = Paths {
            home: Some(&self.home),
            tree: &self.tree,
            kb: &self.tree,
            work: &work,
            trees: &trees,
            roots: &roots,
        };
        let (agent, want) = (AgentId::MAIN, &row.wanted.asked(AgentId::MAIN));
        let one = |act| Ok(Wants::one(act));
        let said = match want.tool.as_str() {
            "run" => effects::run(agent, want, &paths),
            "web" => effects::web(want),
            "kb" => effects::kb(want),
            "edit" => Ok(effects::edit(agent, want, &paths)),
            "read" => Ok(effects::read(agent, want, &paths)),
            "search" => Ok(effects::search(agent, want, &paths)),
            "commit" => Ok(effects::commit(want)),
            "deliver" => one(Act::Deliver),
            "publish" => one(Act::Publish),
            "report" => one(Act::Report),
            "skill" => one(Act::Skill),
            "adopt" => one(Act::Write),
            _ => return None,
        };
        Some(match said {
            Ok(wants) => self.plain(&written(&wants)),
            Err(why) => format!("unread ({why})"),
        })
    }

    /// What the tool makes of a call the engine dispatched, as a suffix.
    pub(super) fn admit(&self, row: &Row, permit: &Permit) -> Result<String, String> {
        let call = permit.call();
        match row.then {
            Then::Nothing => Ok(String::new()),
            Then::Run => self.run(permit),
            Then::Gate { declared, network } => Ok(self.gate(permit, declared, network)),
            Then::Edit => {
                let edit = crate::tools::Edit {
                    work: Default::default(),
                    tree: self.tree.clone(),
                    trees: Default::default(),
                    kb: self.tree.clone(),
                    seen: self.seen(call.agent)?,
                };
                Ok(self.ran(&edit, call))
            }
            Then::Read => {
                let read = crate::tools::Read {
                    work: Default::default(),
                    tree: self.tree.clone(),
                    trees: Default::default(),
                    seen: Seen::default(),
                    retained: Default::default(),
                    pins: Default::default(),
                };
                Ok(self.ran(&read, call))
            }
            Then::Shown => {
                let work = crate::work::Folders::default();
                work.set(&[self.beyond.display().to_string()]);
                let read = crate::tools::Read {
                    work,
                    tree: self.tree.clone(),
                    trees: Default::default(),
                    seen: Seen::default(),
                    retained: Default::default(),
                    pins: Default::default(),
                };
                Ok(self.ran(&read, call))
            }
            Then::Search => {
                let search = crate::tools::Search {
                    work: Default::default(),
                    tree: self.tree.clone(),
                    trees: Default::default(),
                    stops: Default::default(),
                };
                Ok(self.ran(&search, call))
            }
        }
    }

    /// A session that has read `a.txt` and `.git/config` as they are.
    fn seen(&self, agent: AgentId) -> Result<Seen, String> {
        let seen = Seen::default();
        for (at, name) in ["a.txt", ".git/config"].iter().enumerate() {
            let file = self.tree.join(name);
            std::fs::write(&file, "one\n").map_err(|why| why.to_string())?;
            let id = writfold_harness::id::CallId(1_000 + at as u64);
            let digest = crate::seen::digest(b"one\n");
            seen.returned(id, agent, &file, digest, 4, 0..4);
            seen.recorded(id);
        }
        Ok(seen)
    }

    /// The file tools decide as they run: ran over the folders of this test.
    fn ran(&self, tool: &dyn Tool, call: &writfold_harness::tool::Call) -> String {
        let outcome = tool.run(call, &mut |_| {});
        let created = self.beyond.join("there-new");
        if created.exists() {
            // The next cell creates it again.
            drop(std::fs::remove_file(created));
        }
        match outcome.status {
            Status::Ok => String::new(),
            _ => {
                let line = outcome.text.lines().next().unwrap_or_default();
                let words: Vec<&str> = line.split_whitespace().take(9).collect();
                format!(", tool refuses ({})", words.join(" "))
            }
        }
    }

    fn run(&self, permit: &Permit) -> Result<String, String> {
        let call = permit.call();
        let run = crate::tools::Run {
            work: Default::default(),
            tree: self.tree.clone(),
            trees: Default::default(),
            kb: self.tree.clone(),
            given: Default::default(),
            seen: Seen::default(),
            retained: Default::default(),
            stops: Default::default(),
            known: Default::default(),
            roots: Default::default(),
            approvals: Default::default(),
            session: "table".into(),
        };
        run.rights(call, permit.rights());
        if permit.cleared() {
            run.approve(call);
        }
        let want = args::parse(&call.args)?;
        // Containment is taken as there, so the table is one on every machine.
        Ok(match run.admitted(call, &want, Fact::Met) {
            Ok((write, network, open)) => {
                let place = if open { "free" } else { "contained" };
                let write = if write { " +write" } else { "" };
                let network = if network { " +network" } else { "" };
                let kept = match permit.rights().open {
                    writfold_harness::tool::Open::Contained { why, .. } => {
                        format!(" ({})", why.line())
                    }
                    _ => String::new(),
                };
                format!(" {place}{write}{network}{kept}")
            }
            Err(why) => format!(
                ", tool refuses ({})",
                why.lines().next().unwrap_or_default()
            ),
        })
    }

    /// The door of a gate run through the agent, as `writfold-kb` asks it.
    fn gate(&self, permit: &Permit, declared: bool, network: bool) -> String {
        let call = permit.call();
        let kb = crate::tools::Kb {
            kb: self.tree.clone(),
            cwd: self.tree.clone(),
            session: "table".into(),
            trees: Default::default(),
            roots: Default::default(),
            approvals: Default::default(),
            stops: Default::default(),
            given: Default::default(),
        };
        kb.rights(call, permit.rights());
        if permit.cleared() {
            kb.approve(call);
        }
        let approved = kb.network_approved(call.id.0);
        match gate_plan(Door::Agent, true, declared, network, approved) {
            Plan::Contained { network: false } => " contained".into(),
            Plan::Contained { network: true } => " contained +network".into(),
            Plan::Open => " free".into(),
            Plan::Refused(why) => format!(", gate refuses ({why:?})"),
        }
    }
}
