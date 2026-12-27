//! The composer's commands: a leading `/` opens a list, Enter runs the
//! focused one, Esc closes it. A parsed enum and nothing more: no plugin
//! surface, no command the model can see or call. Pure, so the list changes
//! what the operator sees and nothing any agent sees.
mod help;
mod screen;
use crate::cells::Room;
use crate::{
    declared::{self, Declared},
    drafts::{self, Drafts},
    effort,
    models::{self, Models},
    sessions::{self, Sessions},
};
use crate::{
    line::Line,
    list::{self, Around, List, Pick, Row},
    rank::{self, Source},
};
pub use help::help;
pub use screen::Screen;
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
    /// `/settle`: the box for what holds the session, or for the oldest
    /// uncertain call (#1555).
    Settle,
    /// What the session used, as the provider reported it.
    Usage,
    /// The run's plan on a screen of its own (#1654).
    ShowPlan,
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
    /// `/effort`: open the slider (#1375).
    Efforts,
    /// The effort of the model in use; `None` is `default`.
    Effort { word: Option<String>, force: bool },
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
    /// `/goal`, with what was typed after it (#1600).
    Goal(String),
}

/// The commands, in the order the list shows them: those that only show
/// something first, so Enter on a list nobody read changes nothing. A
/// command that is not built is not here.
const COMMANDS: [(&str, &str); 22] = [
    ("/help", "the commands and the keys"),
    ("/status", "sign-in, model, run, policy and what is allowed"),
    ("/usage", "what the session used, on a screen of its own"),
    ("/diff", "the work tree against HEAD"),
    ("/kb", "ask the KB: /kb find WORDS, /kb runs --open"),
    ("/compact", "cut the context now, with a summary"),
    ("/approvals", "the approvals given, with their digests"),
    ("/mode", "how much you are asked: confirm, auto, flow, open"),
    ("/show-plan", "the run's plan and its gates, on one screen"),
    (
        "/goal",
        "hold the session to a goal: /goal WORDS, done, drop",
    ),
    ("/model", "the model and its effort"),
    (
        "/effort",
        "how hard the model thinks: a slider, or /effort WORD",
    ),
    ("/settle", "answer what holds the session, the oldest first"),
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

/// `WORD [--force]` after `/effort` or `/thinking`.
fn effort_of(words: &[&str]) -> Option<Command> {
    let (word, force) = match words {
        [word, "--force"] => (*word, true),
        [word] => (*word, false),
        _ => return None,
    };
    if word == "--force" {
        return None;
    }
    let word = (word != effort::DEFAULT).then(|| word.to_owned());
    Some(Command::Effort { word, force })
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
        ["/settle"] => Ok(Command::Settle),
        ["/usage" | "/cost"] => Ok(Command::Usage),
        ["/show-plan"] => Ok(Command::ShowPlan),
        ["/approvals"] => Ok(Command::Approvals),
        ["/work", ..] => Ok(Command::Work(rest(line, "/work"))),
        ["/goal", ..] => Ok(Command::Goal(rest(line, "/goal"))),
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
        // `/thinking` is what the hand may look for: read as `/effort`.
        ["/effort" | "/thinking"] => Ok(Command::Efforts),
        ["/effort" | "/thinking", words @ ..] => {
            effort_of(words).ok_or_else(|| Refused::Unknown(line.to_owned()))
        }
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

fn command_row(run: &str, help: &str, letters: &str) -> Row {
    let word = run.strip_prefix('/').unwrap_or(run);
    Row {
        id: run.to_owned(),
        label: run.to_owned(),
        marks: rank::shifted_marks(word, letters, 1),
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

fn command_rows(letters: &str) -> Vec<Row> {
    let items = (COMMANDS.iter().enumerate()).map(|(order, &(run, help))| {
        let word = run.strip_prefix('/').unwrap_or(run);
        let fields = if run == "/effort" {
            ["effort", "thinking"]
        } else {
            [word, word]
        };
        (fields, order, (run, help))
    });
    let (ranked, _) = rank::rank_fields(items, letters, Source::Commands);
    ranked
        .into_iter()
        .map(|(run, help)| command_row(run, help, letters))
        .collect()
}

fn revoke_rows(approvals: &[Granted], letters: &str) -> Vec<Row> {
    let within = letters
        .get(.."approvals".len())
        .is_some_and(|head| head.eq_ignore_ascii_case("approvals"));
    if !within {
        return Vec::new();
    }
    let entries: Vec<(String, String)> = (approvals.iter())
        .filter(|held| !held.once)
        .map(|held| {
            (
                format!("approvals revoke {}", held.id),
                format!("revoke {}: {}", held.reach, held.words),
            )
        })
        .collect();
    let items = (entries.iter().enumerate())
        .map(|(order, (word, help))| ([word.as_str()], order, (word.as_str(), help.as_str())));
    let (ranked, _) = rank::rank_fields(items, letters, Source::Commands);
    ranked
        .into_iter()
        .map(|(word, help)| command_row(&format!("/{word}"), help, letters))
        .collect()
}

fn skill_rows(declared: &Declared, loaded: &BTreeSet<String>, letters: &str) -> Vec<Row> {
    let items = (declared.skills.iter().enumerate())
        .filter(|(_, def)| !names().any(|name| name.strip_prefix('/') == Some(def.id.as_str())))
        .map(|(order, def)| {
            let tie = if letters.is_empty() {
                (None, order)
            } else {
                (Some(def.id.as_str()), order)
            };
            ([def.id.as_str()], tie, def)
        });
    let (ranked, _) = rank::rank_fields(items, letters, Source::Skills);
    ranked
        .into_iter()
        .map(|def| Row {
            id: format!("/{} ", def.id),
            label: format!("/{}", def.id),
            marks: rank::shifted_marks(&def.id, letters, 1),
            ..declared::row("", def, loaded.contains(&def.id))
        })
        .collect()
}

/// The rows for what is typed, and the header over them: the commands that
/// match it through `words::rank`, after `/approvals` one revoke for each
/// approval in force, after `/model ` the models, after `/resume ` the
/// sessions, after `/skills ` and `/agents ` what is declared. A row's
/// identity is the line it runs.
pub fn rows(typed: &str, known: Known<'_>) -> (String, Vec<Row>) {
    let typed = typed.trim_start();
    let listed = effort::rows(known.models, typed);
    if let Some(found) = listed
        .or_else(|| models::rows(known.models, typed))
        .or_else(|| sessions::rows(known.sessions, typed))
        .or_else(|| drafts::rows(known.drafts, typed))
        .or_else(|| declared::rows(known.declared, known.loaded, typed))
    {
        return found;
    }
    let Some(letters) = typed.strip_prefix('/') else {
        return (String::new(), Vec::new());
    };
    let mut rows = command_rows(letters);
    rows.extend(revoke_rows(known.approvals, letters));
    rows.extend(skill_rows(known.declared, known.loaded, letters));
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
    /// ← and → on the slider.
    Lower,
    Higher,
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

/// The state of the command list: the row in focus, and whether Esc closed
/// it for the text as it stands.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Menu {
    list: List,
    /// The cursor of the slider under the list of models.
    level: List,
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
        if let Some((head, letters)) = effort::letters(typed)
            && !rows.is_empty()
            && key != Key::Esc
        {
            return self.slid(key, (typed, head, letters), rows);
        }
        match key {
            Key::Esc => {
                self.closed = true;
                None
            }
            Key::Tab => {
                let row = rows.get(self.list.at(rows)?)?;
                Some(Did::Fill(row.id.clone()))
            }
            Key::Lower | Key::Higher => None,
            Key::Allow => {
                let line = self.on(rows)?;
                let id = line.strip_prefix(models::WORD)?.trim_end();
                let listed = !typed.strip_prefix(models::WORD)?.contains(' ');
                listed.then(|| Did::Allow(id.to_owned()))
            }
            Key::List(key) => match self.list.key(key, rows) {
                Some(Pick::Row(run)) if skill_row(&run) => Some(Did::Fill(run)),
                Some(Pick::Row(run)) => Some(Did::Run(run.trim_end().to_owned())),
                Some(Pick::Off(why)) => Some(Did::Say(why)),
                None => (key == list::Key::Enter).then(|| Did::Run(typed.trim().to_owned())),
            },
        }
    }

    /// The slider's cursor: the row moved to, else where it starts.
    pub fn cursor(&self, typed: &str, rows: &[Row]) -> Option<usize> {
        let moved = (self.list.focused()).and_then(|id| rows.iter().position(|row| row.id == id));
        let (_, letters) = effort::letters(typed)?;
        moved.or_else(|| effort::start(rows, effort::used_word(rows), letters))
    }

    /// One key of the slider. ↑ and ↓ do nothing, so the prompt's history
    /// cannot replace the text under it.
    fn slid(
        &mut self,
        key: Key,
        (typed, head, letters): (&str, &str, &str),
        rows: &[Row],
    ) -> Option<Did> {
        let cursor = self.cursor(typed, rows);
        // With no cursor, a move starts where the slider opens.
        let from = cursor.or_else(|| effort::start(rows, effort::used_word(rows), ""))?;
        let on = |at: usize| rows.get(at).map(|row| row.id.clone());
        match key {
            Key::Lower | Key::Higher => {
                let last = rows.len().saturating_sub(1);
                let to = if matches!(key, Key::Lower) {
                    from.saturating_sub(1)
                } else {
                    from.saturating_add(1).min(last)
                };
                self.list = List::on(on(to)?);
                (!letters.is_empty()).then(|| Did::Fill(head.to_owned()))
            }
            Key::List(key @ (list::Key::PageUp | list::Key::PageDown)) => {
                self.list = List::on(on(from)?);
                self.list.key(key, rows);
                None
            }
            Key::List(list::Key::Enter) => {
                let run = cursor.and_then(on);
                Some(Did::Run(run.unwrap_or_else(|| typed.trim().to_owned())))
            }
            Key::Tab => cursor.and_then(on).map(Did::Fill),
            Key::List(list::Key::Up | list::Key::Down) | Key::Allow | Key::Esc => None,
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

/// Whether a row is a skill's: `/ID `, and no command's word.
fn skill_row(run: &str) -> bool {
    let word = run.strip_suffix(' ').unwrap_or_default();
    word.starts_with('/') && !word.contains(' ') && !names().any(|name| name == word)
}

fn rest(line: &str, command: &str) -> String {
    let rest = line.trim_start().strip_prefix(command);
    rest.unwrap_or_default().trim().to_owned()
}

#[cfg(test)]
mod tests;
