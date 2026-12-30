//! `writfold-agent show` (#1843): fleet counters folded from a recorded
//! session journal. Read-only: takes no lock and writes nothing, so a running
//! session can be inspected safely.
use crate::{journal, last_word, sessions::Folder, start, theme::Theme};
use clap::Parser;
use std::{
    io::{self, IsTerminal as _, Write},
    path::PathBuf,
    process::ExitCode,
};

pub mod fold;
mod json;
pub mod model;
mod rows;
mod stream;
#[cfg(test)]
mod tests;

/// The narrowest and widest columns the rows are laid at.
const WIDTHS: (usize, usize) = (80, 120);

#[derive(Parser)]
#[command(
    name = "writfold-agent show",
    about = "Fleet counters folded from a recorded session journal"
)]
struct Options {
    /// Journal file to inspect, in place of this work tree's latest session.
    #[arg(value_name = "FILE", conflicts_with_all = ["session", "kb"])]
    file: Option<PathBuf>,
    /// Inspect one session of this work tree by ID.
    #[arg(long, value_name = "ID")]
    session: Option<String>,
    /// The project knowledge base whose journals are read (default: as a
    /// session would choose it).
    #[arg(long, value_name = "DIR")]
    kb: Option<PathBuf>,
    /// Print the counters as JSON.
    #[arg(long)]
    json: bool,
}

/// Handle `writfold-agent show ...`, or `None` when the command is another's.
pub fn main_with(args: &[String]) -> Option<ExitCode> {
    let (first, _) = args.split_first()?;
    if first != "show" {
        return None;
    }
    let options = match Options::try_parse_from(args) {
        Ok(options) => options,
        Err(why) => {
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
    let path = match &options.file {
        Some(file) => file.clone(),
        None => resolve_journal(options)?,
    };
    let read = match journal::view(&path) {
        Ok(Some(read)) => read,
        Ok(None) => return Err(format!("no such journal: {}", path.display())),
        Err(journal::Refused::Damaged(line, why)) => {
            return Err(format!("journal damaged at line {line}: {why}"));
        }
        Err(why) => return Err(why.to_string()),
    };
    let report = fold::fold(&read);
    let said = |why: io::Error| why.to_string();
    if options.json {
        writeln!(out, "{}", json::of(&report)).map_err(said)?;
        return Ok(());
    }
    let theme = Theme::detect();
    let width = match io::stdout().is_terminal() {
        true => crossterm::terminal::size().map_or(WIDTHS.0, |(columns, _)| usize::from(columns)),
        false => WIDTHS.0,
    };
    for line in rows::of(&report, width.min(WIDTHS.1), theme.measure()) {
        crate::theme::write_line(out, &theme, line.trim_end()).map_err(said)?;
    }
    Ok(())
}

fn resolve_journal(options: &Options) -> Result<PathBuf, String> {
    let cwd = std::env::current_dir().map_err(|why| why.to_string())?;
    let home = std::env::home_dir().ok_or("no home folder")?;
    let kb = start::kb(options.kb.clone(), &cwd, &home)?;
    if !kb.root.exists() {
        return Err("no knowledge base found for this work tree".to_owned());
    }
    let folder = Folder::of(&kb.root, &cwd)?;
    if let Some(id) = &options.session {
        folder.check_read(id)?;
        return Ok(folder.path(id));
    }
    latest_journal(&folder.journals())
        .ok_or_else(|| "no session journal found for this work tree".to_owned())
}

fn latest_journal(paths: &[PathBuf]) -> Option<PathBuf> {
    paths
        .iter()
        .max_by_key(|path| {
            let mtime = std::fs::metadata(path)
                .and_then(|meta| meta.modified())
                .ok();
            (mtime, path.file_name().map(std::ffi::OsStr::to_os_string))
        })
        .cloned()
}

#[cfg(test)]
pub(crate) fn run_to_string(file: &std::path::Path, as_json: bool) -> Result<String, String> {
    let options = Options {
        file: Some(file.to_path_buf()),
        session: None,
        kb: None,
        json: as_json,
    };
    let mut buf = Vec::new();
    run(&options, &mut buf)?;
    String::from_utf8(buf).map_err(|why| why.to_string())
}
