//! The files the cells are read from, and each tool's own admission.
use super::{Said, rows::Row};
use crate::seen::Seen;
use crate::tools::effects::{self, Paths};
use crate::tools::run::args;
use std::path::PathBuf;
use writfold_core::guard::Fact;
use writfold_core::native::authority::{self, Effect, Start};
use writfold_core::native::mode;
use writfold_harness::claim::Claims;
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
    /// A read the host makes for a path the prompt names with `@`.
    Attached,
    Search,
    /// A read of a file in a work folder beyond the tree.
    Shown,
}

mod files;
use files::{LISTED, SCOPES, off, table_block, web_scopes};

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
    pub(super) root: PathBuf,
    pub tree: PathBuf,
    pub beyond: PathBuf,
    pub home: PathBuf,
}

impl Place {
    pub(super) fn new() -> Result<Place, String> {
        let said = |why: std::io::Error| why.to_string();
        let guard = Dir::new("authority-table").map_err(said)?;
        let root = std::fs::canonicalize(&guard).map_err(said)?;
        let (tree, beyond, home) = (root.join("tree"), root.join("beyond"), root.join("home"));
        let own = home.join(".config/writfold");
        let another = beyond.join(".git");
        for folder in [
            tree.join(".git"),
            another.clone(),
            home.join(".ssh"),
            own.clone(),
        ] {
            std::fs::create_dir_all(folder).map_err(said)?;
        }
        for file in [
            tree.join("a.txt"),
            tree.join(".git/config"),
            beyond.join("there"),
            home.join(".ssh/key"),
            home.join(".bashrc"),
            own.join("auth.json"),
            own.join("harness.toml"),
            another.join("config"),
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
        let base_scopes: Vec<String> = SCOPES.iter().map(|s| (*s).to_owned()).collect();
        let mut all_with_outside = base_scopes.clone();
        all_with_outside.push("outside".to_owned());
        let listed_web = web_scopes(&LISTED);
        let operator = match said {
            Said::Held => {
                let mut held = base_scopes.clone();
                held.extend(listed_web);
                format!(
                    "{}{}",
                    table_block("hold", &held),
                    table_block("ask", &["outside".to_owned()])
                )
            }
            Said::Ask => format!(
                "{}{}",
                table_block("hold", &listed_web),
                table_block("ask", &all_with_outside)
            ),
            Said::Off => format!(
                "{}{}",
                table_block("hold", &listed_web),
                table_block("never", &all_with_outside)
            ),
            Said::NetworkOff => {
                format!("{}{}", table_block("hold", &listed_web), off(&["network"]))
            }
            Said::ChangeOff => format!("{}{}", table_block("hold", &listed_web), off(&["change"])),
            Said::FoldersOff => format!(
                "{}{}",
                table_block("hold", &listed_web),
                off(&["read", "write"])
            ),
            Said::PublishOff => {
                format!("{}{}", table_block("hold", &listed_web), off(&["publish"]))
            }
            Said::OutsideOff => {
                format!("{}{}", table_block("hold", &listed_web), off(&["outside"]))
            }
            _ => table_block("hold", &listed_web),
        };
        let mut project_never: Vec<String> = if said == Said::ProjectNo {
            all_with_outside
        } else {
            Vec::new()
        };
        if never {
            project_never.push("outside:cargo publish".to_owned());
        }
        let mut project = String::new();
        if !project_never.is_empty() {
            project.push_str(&table_block("never", &project_never));
        }
        if said == Said::ProjectNo {
            project.push_str(&table_block(
                "only",
                &["web:https://listed.example".to_owned()],
            ));
        }
        let mine = self.home.join(".config/writfold/harness.toml");
        let theirs = self.tree.join(".writfold/harness.toml");
        for (file, text) in [(&mine, operator), (&theirs, project)] {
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
        Some(match self.said(row)? {
            Ok(wants) => self.plain(&written(&wants)),
            Err(why) => self.plain(&format!("unread ({why})")),
        })
    }

    /// What the row's tool says the call does, as the host journals it.
    pub(super) fn said(&self, row: &Row) -> Option<Result<Wants, String>> {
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
        Some(match want.tool.as_str() {
            "run" => effects::run(agent, want, &paths),
            "web" => {
                let listed = LISTED.map(str::to_owned);
                effects::web(want, &listed, &crate::authority_table::fixed_names())
            }
            // One checker that declares the network and one that does not.
            "kb" => {
                let checkers = [("links", true), ("src", false)];
                effects::kb(want, &checkers.map(|(name, net)| (name.to_owned(), net)))
            }
            "edit" => effects::edit(agent, want, &paths),
            "read" => effects::read(agent, want, &paths),
            "search" => effects::search(agent, want, &paths),
            "compose" => one(Act::Read),
            "commit" | "forward" => Ok(effects::commit(want)),
            "push" => Ok(effects::push(want)),
            "worktree" => Ok(effects::worktree(agent, want, &paths)),
            "deliver" => one(Act::Deliver),
            "publish" => one(Act::Publish),
            "report" => one(Act::Report),
            "skill" => one(Act::Skill),
            "adopt" => one(Act::Write),
            _ => return None,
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
                self.ran(&edit, (permit, &Default::default()))
            }
            Then::Read | Then::Attached => {
                let read = crate::tools::Read {
                    pictures: Default::default(),
                    work: Default::default(),
                    tree: self.tree.clone(),
                    kb: self.tree.clone(),
                    trees: Default::default(),
                    seen: Seen::default(),
                    retained: Default::default(),
                    pins: Default::default(),
                };
                self.ran(&read, (permit, &Default::default()))
            }
            Then::Shown => {
                let work = crate::work::Folders::default();
                work.set(&[self.beyond.display().to_string()]);
                let read = crate::tools::Read {
                    pictures: Default::default(),
                    work: work.clone(),
                    tree: self.tree.clone(),
                    kb: self.tree.clone(),
                    trees: Default::default(),
                    seen: Seen::default(),
                    retained: Default::default(),
                    pins: Default::default(),
                };
                self.ran(&read, (permit, &work))
            }
            Then::Search => {
                let search = crate::tools::Search {
                    work: Default::default(),
                    tree: self.tree.clone(),
                    trees: Default::default(),
                    stops: Default::default(),
                };
                self.ran(&search, (permit, &Default::default()))
            }
        }
    }

    /// A session that has read `a.txt` and `.git/config` as they are, and
    /// resets the beyond-tree and home files so each cell sees the same bytes.
    fn seen(&self, agent: AgentId) -> Result<Seen, String> {
        let seen = Seen::default();
        for file in [self.beyond.join("there"), self.home.join(".bashrc")] {
            if file.exists() {
                std::fs::write(&file, "one\n").map_err(|why| why.to_string())?;
            }
        }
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
    /// A tool that claims an act it was not given fails the table (#1430).
    fn ran(
        &self,
        tool: &dyn Tool,
        (permit, work): (&Permit, &crate::work::Folders),
    ) -> Result<String, String> {
        let call = permit.call();
        let (trees, roots) = (Default::default(), Default::default());
        let paths = Paths {
            home: Some(&self.home),
            tree: &self.tree,
            kb: &self.tree,
            work,
            trees: &trees,
            roots: &roots,
        };
        let claims = Claims::new(call, permit.allowed(), &paths);
        let outcome = tool.run(call, &claims, &mut |_| {});
        if let Some(fault) = claims.faults().first() {
            return Err(format!("{}: {fault}", call.tool));
        }
        let created = self.beyond.join("there-new");
        if created.exists() {
            // The next cell creates it again.
            drop(std::fs::remove_file(created));
        }
        Ok(match outcome.status {
            Status::Ok => String::new(),
            _ => {
                let line = outcome.text.lines().next().unwrap_or_default();
                let words: Vec<&str> = line.split_whitespace().take(9).collect();
                format!(", tool refuses ({})", words.join(" "))
            }
        })
    }

    fn run(&self, permit: &Permit) -> Result<String, String> {
        let call = permit.call();
        let run = crate::tools::Run {
            work: Default::default(),
            tree: self.tree.clone(),
            trees: Default::default(),
            kb: self.tree.clone(),
            seen: Seen::default(),
            retained: Default::default(),
            stops: Default::default(),
            known: Default::default(),
            roots: Default::default(),
            session: "table".into(),
        };
        let want = args::parse(&call.args)?;
        // Containment is taken as there, so the table is one on every machine.
        Ok(match run.admitted(&want, (permit.allowed(), Fact::Met)) {
            Ok((write, network, open)) => {
                let place = if open { "free" } else { "contained" };
                let write = if write { " +write" } else { "" };
                let network = if network { " +network" } else { "" };
                let why = permit.allowed().dropped.first();
                let kept = why.map_or(String::new(), |dropped| {
                    format!(" ({})", dropped.why.line())
                });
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
        let approved = crate::tools::network_approved(permit.allowed());
        // A free run takes the command-line door for an undeclared gate.
        let free = permit.allowed().free() && !declared;
        if !free && !declared {
            return ", gate refuses (Undeclared)".into();
        }
        if !free && network && !approved {
            return ", gate refuses (Network)".into();
        }
        let effect = |act, at| Effect {
            act,
            at,
            name: Vec::new(),
            call: 0,
        };
        let mut held = vec![effect(Act::Gate, writfold_harness::wants::At::Tree)];
        if network && (free || approved) {
            held.push(effect(Act::Reach, writfold_harness::wants::At::Beyond));
        }
        if free {
            held.push(effect(Act::Run, writfold_harness::wants::At::Guarded));
        }
        match authority::binds(&held, Fact::Met) {
            Start::Contained { network: false, .. } => " contained".into(),
            Start::Contained { network: true, .. } => " contained +network".into(),
            Start::Free => " free".into(),
            Start::Refused(why) => format!(", gate refuses ({why:?})"),
        }
    }
}
