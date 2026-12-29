//! `/help`: the commands and the keys, as the pager shows them.
use super::COMMANDS;
use crate::{
    decide::Deciding,
    line::{Line, Tone},
    status::{self, Held},
};

/// `/help`: the version, the commands as the list has them, and the keys
/// from the table the status hints use, so it names no key nothing reads.
pub fn help(version: &str) -> Vec<Line> {
    help_with(version, false)
}

/// [`help`] naming `shift+enter` for a new line when supported by the terminal (#1803).
pub fn help_with(version: &str, shift_enter: bool) -> Vec<Line> {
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
            let keys = if shift_enter && hint.pressed.contains(&status::Pressed::Newline) {
                "shift+enter"
            } else {
                hint.keys
            };
            let row = (keys.to_owned(), hint.does.to_owned());
            if !rows.contains(&row) {
                rows.push(row);
            }
        }
        section(title, rows);
    }
    out
}

/// The states whose keys `/help` lists, under the name of each.
const KEYS: [(&str, &[Held]); 10] = [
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
    (
        "In a list under the prompt",
        &[
            Held::Menu,
            Held::Rewind,
            Held::Slider { levels: true },
            Held::Models { levels: true },
        ],
    ),
    (
        "On or in a long paste",
        &[Held::Paste { open: false }, Held::Paste { open: true }],
    ),
    ("In the agent list", &[Held::List]),
    ("In an opened agent", &[Held::Open]),
    ("In a box that asks you", &[Held::Decide(Deciding::ALL)]),
    ("In the pager", &[Held::Pager]),
    ("On the /usage screen", &[Held::Usage]),
    ("On the /mode screen", &[Held::Modes]),
    ("On the /show-plan screen", &[Held::Plan]),
];
