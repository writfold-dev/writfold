//! The composer's commands: a leading `/` opens a menu, Enter runs the
//! selected one, Esc closes it. A parsed enum and nothing more: no plugin
//! surface, no command the model can see or call. A pure reducer, so the
//! menu changes what the operator sees and nothing any agent sees.
use crate::{
    layout::{self, Room},
    line::{Fill, Line, Tone},
};
use writfold_harness::event::Granted;

/// A command the operator can run.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Command {
    /// Show the approvals given, each with its digest.
    Approvals,
    /// Revoke one session approval.
    Revoke(u64),
    /// Sign in to the provider (RFC harness-login): opens the login box.
    Login,
    /// Remove the stored sign-in.
    Logout,
    /// Say how the session is signed in: never a secret.
    Status,
}

/// Why a line is not a command.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Refused {
    /// Not a slash line: it is a prompt.
    NotACommand,
    /// A slash line that names no command.
    Unknown(String),
}

/// Read a submitted line. A line that does not start with `/` is a prompt.
pub fn parse(line: &str) -> Result<Command, Refused> {
    let line = line.trim();
    let Some(rest) = line.strip_prefix('/') else {
        return Err(Refused::NotACommand);
    };
    let words: Vec<&str> = rest.split_whitespace().collect();
    match words.as_slice() {
        ["approvals"] => Ok(Command::Approvals),
        ["login"] => Ok(Command::Login),
        ["logout"] => Ok(Command::Logout),
        ["status"] => Ok(Command::Status),
        ["approvals", "revoke", id] => {
            id.parse().ok().map(Command::Revoke).ok_or_else(|| {
                Refused::Unknown(format!("/approvals revoke {id}: a number is needed"))
            })
        }
        _ => Err(Refused::Unknown(line.to_owned())),
    }
}

/// One line of the menu: the text it runs and what it does.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Item {
    pub run: String,
    pub help: String,
}

/// What the menu offers for what is typed: the commands that begin with
/// it, and, once `/approvals ` is typed, one revoke for each approval in
/// force.
pub fn items(typed: &str, approvals: &[Granted]) -> Vec<Item> {
    let typed = typed.trim_start();
    let row = |run: &str, help: &str| Item {
        run: run.to_owned(),
        help: help.to_owned(),
    };
    let mut all = vec![row(
        "/approvals",
        "list the approvals given, with their digests",
    )];
    for held in approvals.iter().filter(|held| !held.once) {
        all.push(Item {
            run: format!("/approvals revoke {}", held.id),
            help: format!("revoke {}: {}", held.reach, held.words),
        });
    }
    all.push(row("/login", "sign in with ChatGPT or an API key"));
    all.push(row("/logout", "remove the stored sign-in"));
    all.push(row("/status", "how this session is signed in"));
    all.into_iter()
        .filter(|item| item.run.starts_with(typed) || typed.starts_with(&item.run))
        .filter(|item| !(item.run == "/approvals" && typed.starts_with("/approvals ")))
        .collect()
}

/// A key the menu takes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Key {
    Up,
    Down,
    /// Run the selected command.
    Enter,
    /// Close the menu; the text stays.
    Esc,
}

/// The menu's state: which row is selected, and whether Esc closed it for
/// the text as it stands.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Menu {
    pub selected: usize,
    pub closed: bool,
}

impl Menu {
    /// Whether the menu shows for this text: it begins with `/` and is one
    /// line.
    pub fn shows(&self, typed: &str) -> bool {
        !self.closed && typed.starts_with('/') && !typed.contains('\n')
    }

    /// The text changed: the menu opens again, from the top.
    pub fn typed(&mut self) {
        *self = Menu::default();
    }

    /// One key. Enter gives the line to run: the selected item, or what is
    /// typed when nothing matches it.
    pub fn key(&mut self, key: Key, typed: &str, list: &[Item]) -> Option<String> {
        match key {
            Key::Up => self.selected = self.selected.saturating_sub(1),
            Key::Down => {
                self.selected = self
                    .selected
                    .saturating_add(1)
                    .min(list.len().saturating_sub(1))
            }
            Key::Esc => self.closed = true,
            Key::Enter => {
                return Some(match list.get(self.selected) {
                    Some(item) => item.run.clone(),
                    None => typed.trim().to_owned(),
                });
            }
        }
        None
    }

    /// The menu's rows: one per item, the selected one filled.
    pub fn lines(&self, list: &[Item], room: Room) -> Vec<Line> {
        let width = list
            .iter()
            .map(|item| item.run.chars().count())
            .max()
            .unwrap_or(0);
        list.iter()
            .enumerate()
            .map(|(index, item)| {
                let mut line = Line::new(Tone::Plain, "  ");
                line.push(Tone::Accent, &format!("{:<width$}", item.run));
                line.push(Tone::Dim, &format!("  {}", item.help));
                let line = if index == self.selected {
                    line.filled(Fill::Focus)
                } else {
                    line
                };
                layout::fit_line(line, room)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(id: u64, once: bool) -> Granted {
        Granted {
            id,
            once,
            reach: "the network".into(),
            words: "gh pr".into(),
            digest: "sha256:ab".into(),
        }
    }

    #[test]
    fn a_line_is_a_command_a_refusal_or_a_prompt() {
        assert_eq!(parse("/approvals"), Ok(Command::Approvals));
        assert_eq!(parse(" /approvals revoke 3 "), Ok(Command::Revoke(3)));
        assert_eq!(parse("/login"), Ok(Command::Login));
        assert_eq!(parse("/logout"), Ok(Command::Logout));
        assert_eq!(parse("/status"), Ok(Command::Status));
        assert_eq!(parse("fix the bug"), Err(Refused::NotACommand));
        assert!(matches!(parse("/nope"), Err(Refused::Unknown(_))));
        assert!(matches!(
            parse("/approvals revoke x"),
            Err(Refused::Unknown(_))
        ));
    }

    #[test]
    fn the_menu_offers_what_begins_with_the_text_and_a_revoke_per_session_approval() {
        let given = [held(1, false), held(2, true), held(3, false)];
        assert_eq!(items("/", &given).len(), 6);
        assert_eq!(items("/appr", &given)[0].run, "/approvals");
        assert!(items("/x", &given).is_empty());
        let revokes = items("/approvals ", &given);
        let runs: Vec<_> = revokes.iter().map(|item| item.run.as_str()).collect();
        assert_eq!(runs, ["/approvals revoke 1", "/approvals revoke 3"]);
    }

    #[test]
    fn enter_runs_the_selected_item_and_esc_closes_it_without_running() {
        let given = [held(1, false)];
        let list = items("/approvals", &given);
        let mut menu = Menu::default();
        assert!(menu.shows("/"));
        assert_eq!(menu.key(Key::Down, "/approvals", &list), None);
        assert_eq!(menu.selected, 1);
        assert_eq!(menu.key(Key::Down, "/approvals", &list), None);
        assert_eq!(menu.selected, 1, "the selection stays on the last row");
        assert_eq!(
            menu.key(Key::Enter, "/approvals", &list).as_deref(),
            Some("/approvals revoke 1")
        );
        assert_eq!(menu.key(Key::Esc, "/approvals", &list), None);
        assert!(!menu.shows("/approvals"));
        menu.typed();
        assert!(menu.shows("/a"));
        assert!(!menu.shows("a"));
        assert!(!menu.shows("/a\nb"));
    }

    #[test]
    fn enter_with_nothing_matching_runs_what_was_typed() {
        let mut menu = Menu::default();
        assert_eq!(
            menu.key(Key::Enter, " /nope ", &[]).as_deref(),
            Some("/nope")
        );
    }
}
