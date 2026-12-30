//! `writfold sessions count` (#1419): what sessions cost and waste, counted
//! from their journals. A reader: it takes no lock and writes nothing, so a
//! session that runs can be counted. It prints numbers, tool names and
//! classes, never a prompt, path, command or answer, so that the output can
//! be pasted into an issue.
use crate::{journal, last_word, sessions::Folder, start, theme::Theme};
use clap::Parser;
use std::{
    io::{self, IsTerminal as _, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

mod calls;
mod json;
mod rows;
mod tally;

/// The narrowest and the widest the rows are laid at.
const WIDTHS: (usize, usize) = (80, 120);

#[derive(Parser)]
#[command(
    name = "writfold sessions count",
    about = "What this work tree's sessions cost and waste, counted from their journals"
)]
struct Options {
    /// Journal files to count, in place of this work tree's sessions.
    #[arg(value_name = "FILE", conflicts_with_all = ["session", "kb"])]
    files: Vec<PathBuf>,
    /// Count one session of this work tree.
    #[arg(long, value_name = "ID")]
    session: Option<String>,
    /// The project knowledge base whose journals are read (default: as a
    /// session would choose it).
    #[arg(long, value_name = "DIR")]
    kb: Option<PathBuf>,
    /// The same numbers as JSON.
    #[arg(long)]
    json: bool,
}

const USAGE: &str = "usage: writfold sessions count [--session ID | FILE...] [--kb DIR] [--json]";

/// `sessions` and its one verb, or none when the line is another's.
pub fn main_with(args: &[String]) -> Option<ExitCode> {
    let (first, rest) = args.split_first()?;
    if first != "sessions" {
        return None;
    }
    let Some(("count", _)) = rest.split_first().map(|(verb, more)| (verb.as_str(), more)) else {
        last_word::say(USAGE);
        return Some(ExitCode::from(2));
    };
    let options = match Options::try_parse_from(rest) {
        Ok(options) => options,
        Err(why) => {
            // `--help` is told so too, and ends with 0.
            let code = u8::try_from(why.exit_code()).unwrap_or(2);
            let told = why.print();
            return Some(ExitCode::from(if told.is_err() { 1 } else { code }));
        }
    };
    Some(match run(&options, &mut io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            last_word::say(format_args!("writfold: {why}"));
            ExitCode::FAILURE
        }
    })
}

fn run(options: &Options, out: &mut impl Write) -> Result<(), String> {
    let paths = match options.files.is_empty() {
        true => kept(options)?,
        false => options.files.clone(),
    };
    let mut total = tally::Tally::default();
    for path in &paths {
        // Why a line does not parse may quote it, and a path is not said.
        match journal::view(path) {
            Ok(Some(read)) => total.add(&read),
            Ok(None) => total
                .not_counted
                .refused
                .push(unread(path, "no such journal".to_owned())),
            Err(journal::Refused::Damaged(line, _)) => {
                let why = format!("line {line} does not read{}", written_by(path));
                total.not_counted.refused.push(unread(path, why));
            }
            Err(why @ journal::Refused::RequiresContract { .. }) => {
                let why = format!("{why}{}", written_by(path));
                total.not_counted.refused.push(unread(path, why));
            }
            Err(why) => total
                .not_counted
                .refused
                .push(unread(path, why.to_string())),
        }
    }
    let said = |why: io::Error| why.to_string();
    // What could be read is printed all the same.
    let done = match total.not_counted.refused.len() {
        0 => Ok(()),
        1 => Err("1 journal could not be read".to_owned()),
        many => Err(format!("{many} journals could not be read")),
    };
    if options.json {
        writeln!(out, "{}", json::of(&total)).map_err(said)?;
        return done;
    }
    let theme = Theme::detect();
    let width = match io::stdout().is_terminal() {
        true => crossterm::terminal::size().map_or(WIDTHS.0, |(columns, _)| usize::from(columns)),
        false => WIDTHS.0,
    };
    for line in rows::of(&total, width.min(WIDTHS.1), theme.measure()) {
        crate::theme::write_line(out, &theme, line.trim_end()).map_err(said)?;
    }
    done
}

/// A journal that was not counted, by its file's name: a folder is not said.
fn unread(path: &Path, why: String) -> (String, String) {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    (writfold_harness_view::decide::escape(&name), why)
}

/// The builds that a journal which does not read still names.
fn written_by(path: &Path) -> String {
    let Ok(bytes) = std::fs::read(path) else {
        return String::new();
    };
    let builds: Vec<_> = (bytes.split(|byte| *byte == b'\n'))
        .filter_map(journal::stamp::on_line)
        .collect();
    format!(
        " (written by: {})",
        journal::stamp::said(&builds).join(", ")
    )
}

/// The journals of the work tree the command is typed in: one, or all.
fn kept(options: &Options) -> Result<Vec<PathBuf>, String> {
    let cwd = std::env::current_dir().map_err(|why| why.to_string())?;
    let home = std::env::home_dir().ok_or("no home folder")?;
    // A count makes no KB: without one there is no session.
    let explicit = (options.kb.clone()).or_else(|| {
        let fallback = home.join("kb");
        let none = !fallback.exists() && !project_names_one(&cwd);
        none.then_some(fallback)
    });
    let kb = start::kb(explicit, &cwd, &home)?;
    if !kb.root.exists() {
        return Ok(Vec::new());
    }
    let folder = Folder::of(&kb.root, &cwd)?;
    match &options.session {
        Some(id) => {
            folder.check_read(id)?;
            Ok(vec![folder.path(id)])
        }
        None => Ok(folder.journals()),
    }
}

fn project_names_one(cwd: &Path) -> bool {
    start::top_level(cwd).is_some_and(|top| top.join(start::SETTING).is_file())
}

#[cfg(test)]
mod tests;
