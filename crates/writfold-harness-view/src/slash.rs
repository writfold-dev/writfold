//! The composer's commands: a leading `/` opens a list, Enter runs the
//! focused one, Esc closes it. A parsed enum and nothing more: no plugin
//! surface, no command the model can see or call. Pure, so the list changes
//! what the operator sees and nothing any agent sees.
use crate::{
    decide::Deciding,
    layout::Room,
    line::{Line, Tone},
    list::{self, Around, List, Pick, Row},
    status::{self, Held},
};
use crate::{
    declared::{self, Declared},
    drafts::{self, Drafts},
    models::{self, Models},
    sessions::{self, Sessions},
};
use std::collections::BTreeSet;
use writfold_harness::event::{Granted, ModelChoice};

/// A command the operator can run.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Command {
    /// `/mode`: what the mode asks, or a switch to the named one (#1297).
    Mode(Option<writfold_harness::event::Mode>),
    /// The commands and the keys, in the pager.
    Help,
    /// Say how the session is signed in: never a secret.
    Status,
    /// `/status clear`: the uncertain calls were looked at (#972).
    Dismiss,
    /// What the session used, as the provider reported it.
    Usage,
    /// Cut the context now, with words for the summary.
    Compact(String),
    /// The work tree against `HEAD`, in the pager.
    Diff,
    /// One Core verb that reads, as typed after `/kb`.
    Kb(String),
    /// The work folders (#1293), as typed after `/work`: nothing to list
    /// them, a folder to add, or `drop N`.
    Work(String),
    /// The list of declared skills.
    Skills,
    /// Load this one for the main agent.
    Load(String),
    /// The list of declared agent profiles.
    Agents,
    /// A profile picked there: only the model spawns.
    Agent(String),
    /// Show the approvals given, each with its digest.
    Approvals,
    /// Revoke one session approval.
    Revoke(u64),
    /// Open the list of models.
    Models,
    /// Use this model from the next request (#848).
    /// The model to use, and whether it was insisted on with `--force`:
    /// then neither its name nor its effort is checked.
    Model(ModelChoice, bool),
    /// Open the list of earlier sessions.
    Sessions,
    /// Open the list of report drafts (#890).
    Reports,
    /// Show this draft in its box.
    Report(String),
    /// End this session and open this one (#849).
    Resume(String),
    /// End this session and start another.
    New,
    /// Sign in to the provider (RFC harness-login): opens the login box.
    Login,
    /// Remove the stored sign-in.
    Logout,
    /// Leave, as Ctrl+D does.
    Quit,
}

/// The commands, in the order the list shows them: those that only show
/// something first, so Enter on a list nobody read changes nothing. A
/// command that is not built is not here.
const COMMANDS: [(&str, &str); 18] = [
    ("/help", "the commands and the keys"),
    ("/status", "sign-in, model, run, policy and what is allowed"),
    ("/usage", "what the session used, on a screen of its own"),
    ("/diff", "the work tree against HEAD"),
    ("/kb", "ask the KB: /kb find WORDS, /kb runs --open"),
    ("/compact", "cut the context now, with a summary"),
    ("/approvals", "the approvals given, with their digests"),
    ("/mode", "how much you are asked: confirm, auto, flow, open"),
    ("/model", "the model and its effort"),
    (
        "/work",
        "work folders: /work DIR adds one, /work drop N ends one",
    ),
    ("/skills", "the declared skills; enter loads one"),
    ("/agents", "the declared agent profiles"),
    ("/resume", "an earlier session of this work tree"),
    ("/reports", "reports drafted here; enter reviews one"),
    ("/new", "end this session and start another"),
    ("/login", "sign in with ChatGPT or an API key"),
    ("/logout", "remove the stored sign-in"),
    ("/quit", "leave, as ctrl+d does"),
];

/// The commands' names, as typed.
pub fn names() -> impl Iterator<Item = &'static str> {
    COMMANDS.into_iter().map(|(name, _)| name)
}

/// Whether `text` begins as a command does: `/` and lowercase letters or
/// `-`, up to the first space. `/home/u/x.rs fails` does not.
pub fn commandlike(text: &str) -> bool {
    let first = text.split_whitespace().next().unwrap_or_default();
    first.strip_prefix('/').is_some_and(|word| {
        word.chars()
            .all(|letter| letter.is_ascii_lowercase() || letter == '-')
    })
}

/// Why a line is not a command.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Refused {
    /// Not a command's first word: it is a prompt.
    NotACommand,
    /// A command's first word that names no command.
    Unknown(String),
}

/// `ID [EFFORT] [--force]`.
fn model(words: &[&str]) -> Option<Command> {
    let (words, force) = match words {
        [head @ .., "--force"] => (head, true),
        _ => (words, false),
    };
    let (id, effort) = match words {
        [id] => (id, None),
        [id, effort] => (id, Some((*effort).to_owned())),
        _ => return None,
    };
    let choice = ModelChoice {
        id: (*id).to_owned(),
        effort,
    };
    Some(Command::Model(choice, force))
}

/// Read a submitted line.
pub fn parse(line: &str) -> Result<Command, Refused> {
    let line = line.trim();
    if !commandlike(line) {
        return Err(Refused::NotACommand);
    }
    let words: Vec<&str> = line.split_whitespace().collect();
    match words.as_slice() {
        ["/help"] => Ok(Command::Help),
        ["/status"] => Ok(Command::Status),
        ["/status", "clear"] => Ok(Command::Dismiss),
        ["/usage" | "/cost"] => Ok(Command::Usage),
        ["/approvals"] => Ok(Command::Approvals),
        ["/work", ..] => Ok(Command::Work(rest(line, "/work"))),
        ["/forget", id] => id
            .parse()
            .ok()
            .map(Command::Revoke)
            .ok_or_else(|| Refused::Unknown(format!("/forget {id}: a number is needed"))),
        ["/approvals", "revoke", id] => {
            id.parse().ok().map(Command::Revoke).ok_or_else(|| {
                Refused::Unknown(format!("/approvals revoke {id}: a number is needed"))
            })
        }
        ["/model"] => Ok(Command::Models),
        ["/model", words @ ..] => model(words).ok_or_else(|| Refused::Unknown(line.to_owned())),
        ["/diff"] => Ok(Command::Diff),
        ["/mode"] => Ok(Command::Mode(None)),
        ["/mode", name] => crate::scene::mode::named(name)
            .map(|mode| Command::Mode(Some(mode)))
            .ok_or_else(|| Refused::Unknown(line.to_owned())),
        // Their words are kept as typed: Core's verb line, or the operator's.
        ["/kb", ..] => Ok(Command::Kb(rest(line, "/kb"))),
        ["/compact", ..] => Ok(Command::Compact(rest(line, "/compact"))),
        ["/skills"] => Ok(Command::Skills),
        ["/skills", id] => Ok(Command::Load((*id).to_owned())),
        ["/agents"] => Ok(Command::Agents),
        ["/agents", id] => Ok(Command::Agent((*id).to_owned())),
        ["/resume" | "/sessions"] => Ok(Command::Sessions),
        ["/resume", id] => Ok(Command::Resume((*id).to_owned())),
        ["/reports"] => Ok(Command::Reports),
        ["/reports", id] => Ok(Command::Report((*id).to_owned())),
        // The hand knows it from elsewhere; nothing is cleared.
        ["/new" | "/clear"] => Ok(Command::New),
        ["/login"] => Ok(Command::Login),
        ["/logout"] => Ok(Command::Logout),
        // `/exit` is what the hand may know: read, not listed.
        ["/quit" | "/exit"] => Ok(Command::Quit),
        _ => Err(Refused::Unknown(line.to_owned())),
    }
}

fn command_row(run: &str, help: &str) -> Row {
    Row {
        id: run.to_owned(),
        label: run.to_owned(),
        middle: help.to_owned(),
        ..Row::default()
    }
}

/// What the rows are made from, besides what is typed.
#[derive(Clone, Copy, Debug)]
pub struct Known<'a> {
    pub approvals: &'a [Granted],
    pub models: &'a Models,
    pub sessions: &'a Sessions,
    pub drafts: &'a Drafts,
    pub declared: &'a Declared,
    /// The skills the main agent holds.
    pub loaded: &'a BTreeSet<String>,
}

/// The rows for what is typed, and the header over them: the commands that
/// begin with it, after `/approvals` one revoke for each approval in force,
/// after
/// `/model ` the models, after `/resume ` the sessions, after `/skills ` and
/// `/agents ` what is declared. A row's identity is the line it runs.
pub fn rows(typed: &str, known: Known<'_>) -> (String, Vec<Row>) {
    let typed = typed.trim_start();
    let listed = models::rows(known.models, typed);
    if let Some(found) = listed
        .or_else(|| sessions::rows(known.sessions, typed))
        .or_else(|| drafts::rows(known.drafts, typed))
        .or_else(|| declared::rows(known.declared, known.loaded, typed))
    {
        return found;
    }
    let within = typed.starts_with("/approvals");
    let commands = (COMMANDS.iter())
        .filter(|(run, _)| run.starts_with(typed))
        .map(|(run, help)| command_row(run, help));
    let revokes = (known.approvals.iter())
        .filter(|held| within && !held.once)
        .map(|held| {
            command_row(
                &format!("/approvals revoke {}", held.id),
                &format!("revoke {}: {}", held.reach, held.words),
            )
        })
        .filter(|row| row.id.starts_with(typed));
    let rows: Vec<Row> = commands.chain(revokes).collect();
    // A list of its own says so when it is empty; no command begins with
    // this, and there is no list.
    let header = if rows.is_empty() {
        ""
    } else {
        "commands · enter runs · esc closes"
    };
    (header.to_owned(), rows)
}

/// A key the list of commands takes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Key {
    List(list::Key),
    /// Put the focused command in the prompt.
    Tab,
    /// Close the list; the text stays.
    Esc,
    /// Allow or disallow the model in focus for subagents (#1010).
    Allow,
}

/// What a key asks for.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Did {
    /// Run this line.
    Run(String),
    /// Put this in the prompt.
    Fill(String),
    /// Say why the row in focus cannot be picked.
    Say(String),
    /// Change whether subagents may use this model.
    Allow(String),
}

/// The text of the list one step back, from a model's efforts to the models.
fn up(typed: &str) -> Option<String> {
    let rest = typed.strip_prefix(models::WORD)?;
    rest.contains(' ').then(|| models::WORD.to_owned())
}

/// The state of the command list: the row in focus, and whether Esc closed
/// it for the text as it stands.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Menu {
    list: List,
    closed: bool,
}

impl Menu {
    /// Whether the list shows for this text: one line that begins as a
    /// command does.
    pub fn shows(&self, typed: &str) -> bool {
        !self.closed && typed.starts_with('/') && !typed.contains('\n') && commandlike(typed)
    }

    /// The text changed: the list opens again, from the top.
    pub fn typed(&mut self) {
        *self = Menu::default();
    }

    /// The line the row in focus runs.
    pub fn on<'a>(&self, rows: &'a [Row]) -> Option<&'a str> {
        Some(&rows.get(self.list.at(rows)?)?.id)
    }

    /// One key. Enter runs the focused row, or what is typed when nothing
    /// begins with it.
    pub fn key(&mut self, key: Key, typed: &str, rows: &[Row]) -> Option<Did> {
        match key {
            Key::Esc => match up(typed) {
                Some(text) => Some(Did::Fill(text)),
                None => {
                    self.closed = true;
                    None
                }
            },
            Key::Tab => {
                let row = rows.get(self.list.at(rows)?)?;
                Some(Did::Fill(row.id.clone()))
            }
            Key::Allow => {
                let line = self.on(rows)?;
                let id = line.strip_prefix(models::WORD)?.trim_end();
                let listed = !typed.strip_prefix(models::WORD)?.contains(' ');
                listed.then(|| Did::Allow(id.to_owned()))
            }
            Key::List(key) => match self.list.key(key, rows) {
                // A model typed whole is chosen without its efforts.
                Some(Pick::Row(run)) if run.ends_with(' ') && run.trim_end() != typed => {
                    Some(Did::Fill(run))
                }
                Some(Pick::Row(run)) => Some(Did::Run(run.trim_end().to_owned())),
                Some(Pick::Off(why)) => Some(Did::Say(why)),
                None => (key == list::Key::Enter).then(|| Did::Run(typed.trim().to_owned())),
            },
        }
    }

    pub fn lines(&self, (header, rows): (&str, &[Row]), room: Room) -> Vec<Line> {
        if header.is_empty() {
            return Vec::new();
        }
        let around = Around {
            header: Some(header),
            more: "type to filter",
        };
        self.list.lines(rows, around, room)
    }
}

/// `/help`: the version, the commands as the list has them, and the keys
/// from the table the status hints use, so it names no key nothing reads.
pub fn help(version: &str) -> Vec<Line> {
    let mut out = vec![Line::new(Tone::Strong, format!("Writfold {version}"))];
    let mut section = |title: &str, rows: Vec<(String, String)>| {
        let wide = |key: &String| key.chars().count();
        let width = rows.iter().map(|(key, _)| wide(key)).max().unwrap_or(0);
        out.push(Line::new(Tone::Plain, ""));
        out.push(Line::new(Tone::Strong, title));
        for (key, does) in rows {
            let mut line = Line::new(Tone::Plain, "  ");
            line.push(Tone::Accent, &format!("{key:<width$}"));
            line.push(Tone::Plain, &format!("  {does}"));
            out.push(line);
        }
    };
    let commands = COMMANDS
        .iter()
        .map(|(run, does)| (run.to_string(), does.to_string()));
    section("Commands", commands.collect());
    for (title, states) in KEYS {
        let mut rows: Vec<(String, String)> = Vec::new();
        let shown = states.iter().flat_map(|held| status::hints(*held));
        let more = states.iter().flat_map(|held| status::help_only(*held));
        for hint in shown.chain(more) {
            let row = (hint.keys.to_owned(), hint.does.to_owned());
            if !rows.contains(&row) {
                rows.push(row);
            }
        }
        section(title, rows);
    }
    out
}

/// The states whose keys `/help` lists, under the name of each.
const KEYS: [(&str, &[Held]); 7] = [
    (
        "At the prompt",
        &[
            Held::Editing,
            Held::Prompt {
                working: false,
                rows: true,
            },
            Held::Prompt {
                working: true,
                rows: false,
            },
        ],
    ),
    ("In a list under the prompt", &[Held::Menu, Held::Rewind]),
    ("In the agent list", &[Held::List]),
    ("In an opened agent", &[Held::Open]),
    ("In a box that asks you", &[Held::Decide(Deciding::ALL)]),
    ("In the pager", &[Held::Pager]),
    ("On the /usage screen", &[Held::Usage]),
];

fn rest(line: &str, command: &str) -> String {
    let rest = line.trim_start().strip_prefix(command);
    rest.unwrap_or_default().trim().to_owned()
}

#[cfg(test)]
mod tests;
